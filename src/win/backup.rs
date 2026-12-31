//! 設定的匯出、匯入：選檔案、檢查圖檔、問過使用者才套用。

use super::{desktop, dialog, files, pets, treat};
use ebbisle::backup::{self, commands, imported_pet, place, settle};
use ebbisle::pet::{MAX_IMAGE, too_big};
use ebbisle::settings::{Settings, Treat};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

const NAME: &str = "ebbisle-settings.zip";
/// 問使用者的視窗放得下多少指令；放不下就另外用記事本列出來。
const LINES: usize = 12;
const LETTERS: usize = 900;

/// 回傳有沒有存；使用者按取消就是沒有。
pub fn export(settings: &Settings) -> Result<bool, String> {
    let pet = imported_pet(settings).map(pets::bundle).transpose()?;
    let own = if settings.treat == Treat::Own { treat::own_files() } else { None };
    let file = backup::write(settings, pet.as_ref(), own.as_ref());
    // 寫得進去、讀不回來就沒有意義
    if let Some(why) = backup::read(&file)?.lacks(&pets::list(), false) {
        return Err(why);
    }
    let Some(path) = dialog::save(&t!("匯出設定"), NAME) else { return Ok(false) };
    fs::write(path, file).map(|()| true).map_err(|error| t!("寫不進檔案：{error}", error = error))
}

/// 全部檢查過、使用者也同意了，才放好寵物和食物的圖，回傳要換上的設定。
pub fn import(here: &Settings) -> Result<Option<Settings>, String> {
    let Some(path) = dialog::pick_backup() else { return Ok(None) };
    let file = files::open(&path, 2 * MAX_IMAGE).map_err(|error| error.unwrap_or_else(too_big))?;
    let found = backup::read(&file)?;
    if let Some(pet) = &found.pet {
        pets::can_use(&pet.pet.id)?;
        pets::check(pet)?;
    }
    if let Some((food, eaten)) = &found.treat {
        std::iter::once(food).chain(eaten).try_for_each(|image| treat::check(image))?;
    }
    if let Some(why) = found.lacks(&pets::list(), treat::has_own()) {
        return Err(why);
    }
    if !agreed(&commands(&found.settings))? {
        return Ok(None);
    }
    let new = settle(found.settings, here);
    put(&new, found.pet.iter().flat_map(pets::places).chain(found.treat.iter().flat_map(treat::places)).collect())?;
    if let Some(treat) = &found.treat {
        treat::forget_eaten(treat);
    }
    Ok(Some(new))
}

/// 設定、給收集器的那一份和圖檔一起換上，有一個換不了就都不換。原本的設定留一份。
pub fn put(settings: &Settings, images: Vec<(PathBuf, &[u8])>) -> Result<(), String> {
    let before = match fs::read(files::path(files::SETTINGS)) {
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        found => Some(found.map_err(|error| t!("留不下原本的設定：{error}", error = error))?),
    };
    let text = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
    let mut files: Vec<(PathBuf, &[u8])> = images;
    files.extend(before.as_deref().map(|before| (files::path(files::OLD_SETTINGS), before)));
    files.extend([files::SETTINGS, files::USED].map(|name| (files::path(name), text.as_slice())));
    place(&files).map_err(|error| t!("寫不進檔案：{error}", error = error))
}

/// 把會執行的指令列給使用者看，問要不要。
fn agreed(commands: &[String]) -> Result<bool, String> {
    if commands.is_empty() {
        return Ok(true);
    }
    let list = commands.join("\n\n");
    let short = commands.len() <= LINES && list.chars().count() <= LETTERS;
    let shown = if short {
        list
    } else {
        files::show("import-commands.txt", &list)?;
        t!("一共 {n} 個，列在剛打開的記事本裡。", n = commands.len())
    };
    Ok(desktop::consent(&t!("這份設定會在你的電腦執行下面的指令。\n不認得就按取消，什麼都不會改。\n\n{list}", list = shown)))
}
