//! 寵物的檔案：內建的船長，和使用者匯入到 %LOCALAPPDATA%\ebbisle\pets 的。

use super::treat::{self, Food};
use super::{dialog, files, render};
use ebbisle::backup::place;
use ebbisle::pet::{Bundle, MAX_IMAGE, MAX_TREAT, Pet, too_big, unzip};
use ebbisle::settings::BUILT_IN_PET;
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

const CAPTAIN: &str = include_str!("../../assets/pets/captain/pet.json");
const CAPTAIN_IMAGE: &[u8] = include_bytes!("../../assets/pets/captain/spritesheet.png");

pub struct Loaded {
    pub pet: Pet,
    pub image: Cow<'static, [u8]>,
    /// 牠自己帶的食物。
    pub food: Option<Food>,
}

fn folder() -> PathBuf {
    let folder = files::dir().join("pets");
    let _ = fs::create_dir_all(&folder);
    folder
}

/// 選單要列出的寵物：id 和名稱。
pub fn list() -> Vec<(String, String)> {
    let imported = fs::read_dir(folder()).into_iter().flatten().flatten().filter_map(|entry| {
        let pet = Pet::parse(&fs::read_to_string(entry.path().join("pet.json")).ok()?).ok()?;
        (entry.file_name().to_str() == Some(&pet.id)).then_some((pet.id, pet.name))
    });
    let mut all: Vec<_> = imported.filter(|(id, _)| id != BUILT_IN_PET).collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all.insert(0, (BUILT_IN_PET.into(), t!("船長阿浮")));
    all
}

pub fn load(id: &str) -> Result<Loaded, String> {
    if id == BUILT_IN_PET {
        return Ok(Loaded { pet: Pet::parse(CAPTAIN)?, image: CAPTAIN_IMAGE.into(), food: None });
    }
    let Bundle { pet, files, .. } = bundle(id)?;
    let mut files = files.into_iter();
    let image = files.next().unwrap_or_default().into();
    let food = pet.treat.as_ref().zip(files.next()).map(|(treat, food)| Food { image: food.into(), eaten: files.next().map(Into::into), at: treat.at });
    Ok(Loaded { pet, image, food })
}

/// 匯入過的寵物的全部檔案。
pub fn bundle(id: &str) -> Result<Bundle, String> {
    if !list().iter().any(|(known, _)| known == id) {
        return Err(t!("找不到寵物 {id}", id = id));
    }
    read(&folder().join(id).join("pet.json"))
}

/// 讀 pet.json 或 zip，並確認圖檔真的能用。
fn read(path: &Path) -> Result<Bundle, String> {
    let open = |path: &Path, limit| files::open(path, limit).map_err(|error| error.unwrap_or_else(too_big));
    let zipped = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let found = if zipped {
        unzip(&open(path, 2 * MAX_IMAGE)?)?
    } else {
        let text = fs::read_to_string(path).map_err(|error| t!("讀不到檔案：{error}", error = error))?;
        let pet = Pet::parse(&text)?;
        let files = pet.files().iter().map(|name| open(&path.with_file_name(name), MAX_IMAGE)).collect::<Result<_, _>>()?;
        Bundle { pet, text, files }
    };
    check(&found)?;
    Ok(found)
}

pub fn check(one: &Bundle) -> Result<(), String> {
    let (image, treats) = one.files.split_first().ok_or_else(too_big)?;
    one.pet.check(render::image_size(image).map_err(|error| cannot_open(&error))?)?;
    if treats.iter().any(|image| image.len() > MAX_TREAT) {
        return Err(t!("食物的圖超過 4 MB"));
    }
    treats.iter().try_for_each(|image| treat::check(image))
}

pub fn cannot_open(error: &windows::core::Error) -> String {
    t!("打不開圖檔，這台 Windows 可能不支援這種格式，可改用 PNG（{error}）", error = error)
}

/// 這個 id 能不能匯入。Windows 的資料夾不分大小寫，只差大小寫的會寫進同一個，兩隻都讀不出來。
pub fn can_use(id: &str) -> Result<(), String> {
    if id.eq_ignore_ascii_case(BUILT_IN_PET) {
        return Err(t!("id 不能用 {id}，那是內建的", id = BUILT_IN_PET));
    }
    same_but_for_case(&folder(), id).map_or(Ok(()), |other| Err(t!("已經有寵物 {other}，只差大小寫，請改 pet.json 的 id", other = other)))
}

fn same_but_for_case(folder: &Path, id: &str) -> Option<String> {
    let names = fs::read_dir(folder).ok()?.flatten().filter_map(|entry| entry.file_name().into_string().ok());
    names.filter(|name| name != id).find(|name| name.to_lowercase() == id.to_lowercase())
}

/// 匯入後回傳它的 id。同一個 id 再匯入一次就是更新。
pub fn import(path: &Path) -> Result<String, String> {
    let found = read(path)?;
    can_use(&found.pet.id)?;
    install(&found)?;
    Ok(found.pet.id)
}

pub fn install(one: &Bundle) -> Result<(), String> {
    place(&places(one)).map_err(|error| t!("寫不進寵物資料夾：{error}", error = error))
}

/// 每個檔案要放在哪裡。
pub fn places(one: &Bundle) -> Vec<(PathBuf, &[u8])> {
    let target = folder().join(&one.pet.id);
    let images = one.pet.files().into_iter().zip(&one.files).map(|(name, image)| (target.join(name), image.as_slice()));
    images.chain([(target.join("pet.json"), one.text.as_bytes())]).collect()
}

pub fn open_folder() -> Result<(), String> {
    dialog::open(&folder(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_differs_only_in_case_is_taken() {
        let folder = std::env::temp_dir().join(format!("ebbisle-pets-{}", std::process::id()));
        fs::create_dir_all(folder.join("Cat")).unwrap();
        let found = ["cat", "Cat", "cats"].map(|id| same_but_for_case(&folder, id));
        fs::remove_dir_all(folder).unwrap();
        assert_eq!(found, [Some("Cat".into()), None, None]);
    }
}
