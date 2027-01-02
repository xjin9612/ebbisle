//! 設定的匯出和匯入：一個 zip，裝著設定、正在用的寵物和自己的食物圖。
//!
//! 別人給的檔案可能藏了指令，所以匯入前要把會執行的都列出來。

use crate::pet::{Bundle, MAX_TREAT, Pet, unzip};
use crate::settings::{BUILT_IN_PET, Settings, Treat};
use crate::zip::{entries, pack};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SETTINGS: &str = "settings.json";
const MAX_SETTINGS: usize = 1024 * 1024;
/// 食物的圖和吃完的圖，在 zip 裡的名稱。
const TREATS: [&str; 2] = ["treat/food", "treat/eaten"];

/// 匯入的檔案裡有的東西。
pub struct Backup {
    pub settings: Settings,
    pub pet: Option<Bundle>,
    /// 食物的圖，和吃完的圖。
    pub treat: Option<(Vec<u8>, Option<Vec<u8>>)>,
}

/// `pet` 是匯入的寵物，內建的不必附；`treat` 是自己選的食物圖。
pub fn write(settings: &Settings, pet: Option<&Bundle>, treat: Option<&(Vec<u8>, Option<Vec<u8>>)>) -> Vec<u8> {
    let settings = settle(settings.clone(), &Settings::default());
    let mut files = vec![(SETTINGS.to_string(), serde_json::to_vec_pretty(&settings).unwrap_or_default())];
    if let Some(one) = pet {
        files.push(("pet/pet.json".into(), one.text.clone().into_bytes()));
        files.extend(one.pet.files().into_iter().zip(&one.files).map(|(name, data)| (format!("pet/{name}"), data.clone())));
    }
    if let Some((food, eaten)) = treat {
        files.extend(TREATS.into_iter().zip([Some(food), eaten.as_ref()]).filter_map(|(name, data)| Some((name.into(), data?.clone()))));
    }
    pack(&files)
}

/// 讀 zip，或單獨一份 settings.json。
pub fn read(file: &[u8]) -> Result<Backup, String> {
    let broken = || t!("zip 檔壞了，或是不支援的格式");
    if !file.starts_with(b"PK") {
        return Ok(Backup { settings: settings(file)?, pet: None, treat: None });
    }
    let list = entries(file).ok_or_else(broken)?;
    let find = |name: &str| list.iter().find(|one| one.name == name);
    let open = |name: &str, limit: usize| find(name).map(|one| one.read(file, limit).ok_or_else(broken)).transpose();
    let settings = settings(&open(SETTINGS, MAX_SETTINGS)?.ok_or(t!("這不是 ebbisle 匯出的設定"))?)?;
    let pet = if find("pet/pet.json").is_some() { Some(unzip(file)?) } else { None };
    if let (Some(id), Some(one)) = (&settings.pet, &pet)
        && *id != one.pet.id
    {
        return Err(t!("設定裡的寵物是 {id}，檔案裡的卻是 {other}", id = id, other = one.pet.id));
    }
    let (food, eaten) = (open(TREATS[0], MAX_TREAT)?, open(TREATS[1], MAX_TREAT)?);
    Ok(Backup { settings, pet, treat: food.map(|food| (food, eaten)) })
}

fn settings(text: &[u8]) -> Result<Settings, String> {
    Settings::parse(text).map_err(|why| t!("settings.json {why}", why = why))
}

impl Backup {
    /// 設定要用、但檔案裡沒有的東西；`pets` 是這台電腦能用的寵物，`food` 是有沒有自己的食物圖。
    pub fn lacks(&self, pets: &[(String, String)], food: bool) -> Option<String> {
        let pet = self.settings.pet.as_ref().filter(|id| self.pet.is_none() && !pets.iter().any(|(known, _)| known == *id));
        if let Some(id) = pet {
            return Some(t!("找不到寵物 {id}", id = id));
        }
        (self.settings.treat == Treat::Own && self.treat.is_none() && !food).then(|| t!("檔案裡沒有食物的圖"))
    }
}

/// 跟著電腦走的幾項用 `here` 的：WSL 發行版、收集器、帳號、在哪個螢幕，和現在是不是勿擾。
pub fn settle(settings: Settings, here: &Settings) -> Settings {
    let launch = crate::settings::Launch { account: here.launch.account.clone(), ..settings.launch };
    let quiet = crate::quiet::Quiet { now: here.quiet.now, ..settings.quiet };
    let place = crate::place::Place { screen: here.place.screen.clone(), ..settings.place };
    Settings { quiet, place, distro: here.distro.clone(), collector: here.collector.clone(), launch, ..settings }
}

/// 恢復預設；語言照舊，不然會看不懂。
pub fn reset(here: &Settings) -> Settings {
    settle(Settings { language: here.language.clone(), ..Settings::default() }, here)
}

/// 使用者匯入的寵物的 id；內建的不必附檔案。
pub fn imported_pet(settings: &Settings) -> Option<&str> {
    settings.pet.as_deref().filter(|id| *id != BUILT_IN_PET)
}

/// 這份設定會執行的東西，一行一個。
pub fn commands(settings: &Settings) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(command) = &settings.away.command {
        found.push(t!("離開通知：{command}", command = visible(command)));
    }
    if let Some(command) = &settings.limits_command {
        found.push(t!("額外額度：{command}", command = visible(command)));
    }
    if let Some(command) = &settings.launch.terminal {
        found.push(t!("終端機：{command}", command = visible(command)));
    }
    for one in &settings.shortcuts {
        let said = [&one.open, &one.args, &one.run, &one.folder].into_iter().flatten().map(|part| visible(part)).collect::<Vec<_>>().join("  ");
        found.push(t!("捷徑「{name}」：{command}", name = visible(&one.name), command = said));
    }
    found
}

/// 換行、看不見的和會改變顯示順序的字元寫成編號，指令才不會看起來是別的樣子。
/// 收集器的 approvals.py 也有一份，兩邊用同一組字元測試。
fn visible(text: &str) -> String {
    let hides = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}')
            || matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}')
            || matches!(c, '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
    };
    text.chars().map(|c| if hides(c) { format!("\\u{{{:x}}}", c as u32) } else { c.to_string() }).collect()
}

/// 刪掉寵物資料夾裡的寵物：`pet.json` 和它用到的圖。其他是使用者自己放的，留著，例如改名的備份和連結。
pub fn remove_pets(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())) {
        let home = entry.path();
        let Ok(text) = fs::read_to_string(home.join("pet.json")) else { continue };
        let Ok(pet) = Pet::parse(&text) else { continue };
        if entry.file_name().to_str() != Some(&pet.id) {
            continue;
        }
        for name in pet.files().into_iter().chain(["pet.json"]) {
            let _ = fs::remove_file(home.join(name));
        }
        let _ = fs::remove_dir(home);
    }
    let _ = fs::remove_dir(folder);
}

/// 全部寫好、舊的也留了一份，才一起換上；中途失敗就全部換回去。
pub fn place(files: &[(PathBuf, &[u8])]) -> std::io::Result<()> {
    place_by(files, |from, to| {
        // 收集器正好在讀時換不上，等一下就好
        for _ in 0..3 {
            if fs::rename(from, to).is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        fs::rename(from, to)
    })
}

fn place_by(files: &[(PathBuf, &[u8])], rename: impl Fn(&Path, &Path) -> std::io::Result<()>) -> std::io::Result<()> {
    let beside = |at: &Path, number: usize, kind: &str| at.with_added_extension(format!("ebbisle-{number}.{kind}"));
    // 用過的編號可能是上次換不回去時留下的，裡面是使用者唯一的一份
    let free = |number: &usize| files.iter().all(|(at, _)| ["new", "old"].iter().all(|kind| !beside(at, *number, kind).exists()));
    let number = (1..).find(free).unwrap_or_default();
    let new = |at: &Path| beside(at, number, "new");
    let old = |at: &Path| beside(at, number, "old");
    let ready = files.iter().try_for_each(|(at, data)| {
        at.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(new(at), data)?;
        if at.exists() { fs::copy(at, old(at)).map(|_| ()) } else { Ok(()) }
    });
    let mut changed = Vec::new();
    let done = ready.and_then(|()| {
        files.iter().try_for_each(|(at, _)| {
            rename(&new(at), at)?;
            changed.push(at);
            Ok(())
        })
    });
    let mut stuck = Vec::new();
    if done.is_err() {
        for at in changed {
            if !old(at).exists() {
                let _ = fs::remove_file(at);
            } else if rename(&old(at), at).is_err() {
                stuck.push(old(at));
            }
        }
    }
    for (at, _) in files {
        let _ = fs::remove_file(new(at));
        if !stuck.contains(&old(at)) {
            let _ = fs::remove_file(old(at));
        }
    }
    done.map_err(|error| {
        if stuck.is_empty() {
            return error;
        }
        let list = stuck.iter().map(|at| at.display().to_string()).collect::<Vec<_>>().join("\n");
        std::io::Error::new(error.kind(), t!("{error}。有檔案換不回去，原本的留在：\n{list}", error = error, list = list))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::Shortcut;
    use crate::pet::Pet;

    const PET: &str = r#"{"id":"cat","spritesheetPath":"cat.png","ebbisle":{"treat":{"image":"milk.png"}}}"#;

    fn mine() -> Settings {
        let mut mine = Settings { distro: Some("Ubuntu".into()), collector: "~/x".into(), pet: Some("cat".into()), treat: Treat::Own, ..Default::default() };
        mine.away.command = Some("my-notify".into());
        mine.limits_command = Some("my-limits".into());
        (mine.launch.account, mine.launch.terminal) = (Some("claude-2".into()), Some("wezterm".into()));
        mine.shortcuts = vec![Shortcut { name: "測試".into(), run: Some("npm\ntest".into()), folder: Some("~/app".into()), ..Default::default() }];
        mine
    }

    fn cat() -> Bundle {
        Bundle { pet: Pet::parse(PET).unwrap(), text: PET.into(), files: vec![b"cat".to_vec(), b"milk".to_vec()] }
    }

    #[test]
    fn everything_moves_to_another_computer() {
        let food = (b"food".to_vec(), Some(b"eaten".to_vec()));
        let file = write(&mine(), Some(&cat()), Some(&food));
        let back = read(&file).unwrap();
        assert_eq!((&back.pet.as_ref().unwrap().files, &back.treat), (&cat().files, &Some(food)));
        assert_eq!((back.settings.distro.as_ref(), back.settings.launch.account.as_ref()), (None, None), "這台電腦才有的不寫進去");
        assert_eq!(back.lacks(&[], false), None);
        let there = Settings { distro: Some("Debian".into()), ..Default::default() };
        let used = settle(back.settings, &there);
        assert_eq!((used.distro.as_deref(), used.collector, used.launch.account), (Some("Debian"), there.collector, None));
        assert_eq!((used.away, used.launch.terminal, used.shortcuts), (mine().away, mine().launch.terminal, mine().shortcuts));
    }

    #[test]
    fn nothing_is_taken_when_something_is_wrong() {
        let says = |file: &[u8]| read(file).err().unwrap();
        assert!(says(b"{\n\"feed\": 1}").contains("第 2 行"));
        assert!(says(&pack(&[("a.txt".into(), Vec::new())])).contains("不是 ebbisle"));
        assert!(says(b"PK").contains("zip"));
        let other = Settings { pet: Some("dog".into()), ..Default::default() };
        assert!(says(&write(&other, Some(&cat()), None)).contains("dog"));
        let file = write(&mine(), Some(&cat()), None);
        assert!((0..file.len() - 22).step_by(7).all(|cut| read(&file[..cut]).is_err()));
        let missing = |pets: &[(String, String)], food| read(&write(&mine(), None, None)).unwrap().lacks(pets, food);
        assert!(missing(&[], true).unwrap().contains("cat"));
        let here = [("cat".to_string(), String::new())];
        assert!(missing(&here, false).unwrap().contains("食物") && missing(&here, true).is_none());
    }

    #[test]
    fn files_are_replaced_together_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("ebbisle-place-{}", std::process::id()));
        let (one, two) = (folder.join("a/one"), folder.join("two"));
        place(&[(one.clone(), b"old"), (two.clone(), b"old")]).unwrap();
        // 上層是檔案，寫不進去
        assert!(place(&[(one.clone(), b"new"), (two.join("x"), b"new")]).is_err());
        assert_eq!(fs::read(&one).unwrap(), b"old");
        // 都寫好了，換到一半才失敗：同一個檔案換第二次時，暫存檔已經用掉了
        let fresh = folder.join("fresh");
        assert!(place(&[(one.clone(), b"new"), (fresh.clone(), b"new"), (two.clone(), b"new"), (two.clone(), b"new")]).is_err());
        assert_eq!((fs::read(&one).unwrap(), fs::read(&two).unwrap(), fresh.exists()), (b"old".to_vec(), b"old".to_vec(), false));
        assert_eq!((fs::read_dir(folder.join("a")).unwrap().count(), fs::read_dir(&folder).unwrap().count()), (1, 2), "暫存檔要收掉");
        // 使用者自己留的檔案，成功或失敗都不能動
        let mine = ["one.old", "one.tmp"].map(|name| folder.join("a").join(name));
        mine.iter().for_each(|at| fs::write(at, b"mine").unwrap());
        let kept = || mine.iter().all(|at| fs::read(at).unwrap() == b"mine");
        assert!(place(&[(two.join("x"), b"new"), (one.clone(), b"new")]).is_err() && kept());
        // 換不上去，也換不回來
        let broken = |from: &Path, to: &Path| {
            if to == two || from.extension().unwrap() == "old" { Err(std::io::Error::other("占用中")) } else { fs::rename(from, to) }
        };
        let why = place_by(&[(one.clone(), b"new"), (two.clone(), b"new")], broken).unwrap_err().to_string();
        let left = PathBuf::from(why.lines().last().unwrap());
        assert_eq!(fs::read(&left).unwrap(), b"old", "原本的要留著，也要說在哪裡");
        fs::rename(left, &one).unwrap();
        assert_eq!(fs::read_dir(folder.join("a")).unwrap().count(), 3);
        place(&[(one.clone(), b"new"), (two.clone(), b"new")]).unwrap();
        assert!(kept());
        assert_eq!((fs::read(&one).unwrap(), fs::read(&two).unwrap()), (b"new".to_vec(), b"new".to_vec()));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn removing_pets_leaves_what_the_user_put_there() {
        let folder = std::env::temp_dir().join(format!("ebbisle-remove-{}", std::process::id()));
        for name in ["cat/pet.json", "cat/cat.png", "cat/draft.psd", "cat-backup/pet.json", "cat-backup/cat.png", "notes/a.txt"] {
            let text = if name.ends_with("json") { r#"{"id":"cat","spritesheetPath":"cat.png"}"# } else { "" };
            place(&[(folder.join(name), text.as_bytes())]).unwrap();
        }
        remove_pets(&folder);
        let left = ["cat/pet.json", "cat/cat.png", "cat/draft.psd", "cat-backup/pet.json", "cat-backup/cat.png", "notes/a.txt"];
        let left = left.map(|name| folder.join(name).exists());
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(left, [false, false, true, true, true, true]);
        place(&[(folder.join("cat/pet.json"), br#"{"id":"cat","spritesheetPath":"cat.png"}"#)]).unwrap();
        remove_pets(&folder);
        assert!(!folder.exists());
    }

    #[test]
    #[cfg(unix)]
    fn removing_pets_does_not_follow_links() {
        let folder = std::env::temp_dir().join(format!("ebbisle-linked-{}", std::process::id()));
        place(&[(folder.join("mine/pet.json"), br#"{"id":"cat","spritesheetPath":"cat.png"}"#)]).unwrap();
        fs::create_dir(folder.join("pets")).unwrap();
        std::os::unix::fs::symlink(folder.join("mine"), folder.join("pets/cat")).unwrap();
        remove_pets(&folder.join("pets"));
        let kept = folder.join("mine/pet.json").exists();
        fs::remove_dir_all(&folder).unwrap();
        assert!(kept);
    }

    #[test]
    fn what_could_not_be_put_back_survives_another_try() {
        let folder = std::env::temp_dir().join(format!("ebbisle-again-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (image, settings) = (folder.join("pet.png"), folder.join("settings.json"));
        fs::write(&image, b"original").unwrap();
        fs::write(&settings, b"before").unwrap();
        let files: &[(PathBuf, &[u8])] = &[(image.clone(), b"new"), (settings.clone(), b"after")];
        let busy = |from: &Path, to: &Path| {
            if to == settings || from.extension().unwrap() == "old" { Err(std::io::Error::other("占用中")) } else { fs::rename(from, to) }
        };
        let left = |why: std::io::Error| PathBuf::from(why.to_string().lines().last().unwrap());
        let first = left(place_by(files, busy).unwrap_err());
        let second = left(place_by(files, busy).unwrap_err());
        place(files).unwrap();
        assert_eq!((fs::read(&first).unwrap(), fs::read(&second).unwrap()), (b"original".to_vec(), b"new".to_vec()));
        assert_eq!((fs::read(&settings).unwrap(), fs::read_dir(&folder).unwrap().count()), (b"after".to_vec(), 4));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn every_command_is_listed_as_it_is() {
        let found = commands(&mine());
        assert_eq!(found, ["離開通知：my-notify", "額外額度：my-limits", "終端機：wezterm", "捷徑「測試」：npm\\u{a}test  ~/app"]);
        assert_eq!(visible("a\u{202e}b"), "a\\u{202e}b");
        assert!(commands(&Settings::default()).is_empty());
    }

    #[test]
    fn no_character_is_invisible() {
        #[derive(serde::Deserialize)]
        struct Known {
            hidden: Vec<(String, String)>,
            shown: String,
        }
        let known: Known = serde_json::from_str(include_str!("../collector/tests/characters.json")).unwrap();
        for (first, last) in &known.hidden {
            let code = |text| u32::from_str_radix(text, 16).unwrap();
            for c in (code(first)..=code(last)).filter_map(char::from_u32) {
                assert_eq!(visible(&format!("a{c}b")), format!("a\\u{{{:x}}}b", c as u32));
            }
        }
        assert_eq!(visible(&known.shown), known.shown);
    }

    #[test]
    fn defaults_keep_what_belongs_to_the_computer() {
        let new = reset(&Settings { language: Some("en".into()), ..mine() });
        assert_eq!(
            new,
            Settings { language: Some("en".into()), distro: mine().distro, collector: mine().collector, launch: new.launch.clone(), ..Default::default() }
        );
        assert_eq!((new.launch.terminal, new.launch.account), (None, mine().launch.account));
    }
}
