//! 餵寵物的滑鼠游標：寵物自己帶的、使用者選的，或是魚乾。

use super::{files, pets, render};
use ebbisle::backup::place;
use ebbisle::pet::{MAX_TREAT, check_treat, middle};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::Graphics::Imaging::{
    GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyCursor, HCURSOR, ICONINFO};
use windows::core::{GUID, Interface, Result};

const FISH: &[u8] = include_bytes!("../../assets/fish.png");
const BONE: &[u8] = include_bytes!("../../assets/fishbone.png");
/// 100% 縮放時的邊長。
const SIZE: f32 = 44.0;
/// 使用者選的圖存成這兩個檔案；可能是 PNG 或 WebP，所以沒有副檔名。
const OWN: &str = "food";
const OWN_EATEN: &str = "eaten";
/// 魚嘴在圖上的位置，點擊以這裡為準。
const MOUTH: (f32, f32) = (0.18, 0.21);

/// 食物的圖。
#[derive(Clone)]
pub struct Food {
    pub image: Cow<'static, [u8]>,
    /// 吃完剩下的樣子。
    pub eaten: Option<Cow<'static, [u8]>>,
    /// 點擊的位置在圖上的哪裡，0 到 1。
    pub at: (f32, f32),
}

impl Food {
    pub fn fish() -> Self {
        Self { image: FISH.into(), eaten: Some(BONE.into()), at: MOUTH }
    }

    /// 使用者選的圖。
    pub fn own() -> Option<Self> {
        own_files().map(|(food, eaten)| Self { image: food.into(), eaten: eaten.map(Into::into), at: middle() })
    }
}

fn folder() -> PathBuf {
    files::dir().join("treat")
}

pub fn has_own() -> bool {
    folder().join(OWN).exists()
}

/// 移除時刪掉；使用者自己放進資料夾的留著。
pub fn remove() {
    let folder = folder();
    for name in [OWN, OWN_EATEN] {
        let _ = fs::remove_file(folder.join(name));
    }
    let _ = fs::remove_dir(folder);
}

/// 食物的圖，和吃完的圖。
type Own = (Vec<u8>, Option<Vec<u8>>);

pub fn own_files() -> Option<Own> {
    Some((fs::read(folder().join(OWN)).ok()?, fs::read(folder().join(OWN_EATEN)).ok()))
}

pub fn check(image: &[u8]) -> std::result::Result<(), String> {
    check_treat(render::image_size(image).map_err(|error| pets::cannot_open(&error))?)
}

/// 選一張圖，複製一份留著；旁邊有「檔名-eaten」就一起帶走。
pub fn import(path: &Path) -> std::result::Result<(), String> {
    let open = |path: &Path| files::open(path, MAX_TREAT).map_err(|error| error.unwrap_or_else(|| t!("食物的圖超過 4 MB")));
    let food = open(path)?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let eaten = ["png", "webp"].map(|kind| path.with_file_name(format!("{name}-eaten.{kind}"))).into_iter().find(|path| path.exists());
    let eaten = eaten.map(|path| open(&path)).transpose()?;
    std::iter::once(&food).chain(&eaten).try_for_each(|image| check(image))?;
    keep(&(food, eaten))
}

pub fn keep(treat: &Own) -> std::result::Result<(), String> {
    place(&places(treat)).map(|()| forget_eaten(treat)).map_err(|error| t!("寫不進檔案：{error}", error = error))
}

/// 每個檔案要放在哪裡。
pub fn places((food, eaten): &Own) -> Vec<(PathBuf, &[u8])> {
    let eaten = eaten.iter().map(|eaten| (folder().join(OWN_EATEN), eaten.as_slice()));
    std::iter::once((folder().join(OWN), food.as_slice())).chain(eaten).collect()
}

/// 新的食物沒有吃完的圖時，拿掉上一個留下的。
pub fn forget_eaten((_, eaten): &Own) {
    if eaten.is_none() {
        let _ = fs::remove_file(folder().join(OWN_EATEN));
    }
}

/// 做好的游標。
pub struct Treats {
    pub food: HCURSOR,
    pub eaten: Option<HCURSOR>,
    pub scale: f32,
}

impl Treats {
    pub fn new(food: &Food, scale: f32) -> Result<Self> {
        let size = (SIZE * scale).round() as u32;
        // 先放進來，後面失敗時才會一起收掉
        let mut made = Self { food: cursor(&food.image, size, food.at)?, eaten: None, scale };
        made.eaten = food.eaten.as_ref().map(|image| cursor(image, size, food.at)).transpose()?;
        Ok(made)
    }
}

impl Drop for Treats {
    fn drop(&mut self) {
        for cursor in std::iter::once(self.food).chain(self.eaten) {
            let _ = unsafe { DestroyCursor(cursor) };
        }
    }
}

fn cursor(image: &[u8], size: u32, spot: (f32, f32)) -> Result<HCURSOR> {
    let pixels = pixels(image, size)?;
    let side = size as i32;
    // 遮罩每列以 2 位元組對齊；有透明度時用不到，全填 0
    let mask = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
    unsafe {
        let mask = CreateBitmap(side, side, 1, 1, Some(mask.as_ptr().cast()));
        let color = CreateBitmap(side, side, 1, 32, Some(pixels.as_ptr().cast()));
        let at = |part: f32| (part * size as f32) as u32;
        let made = CreateIconIndirect(&ICONINFO { fIcon: false.into(), xHotspot: at(spot.0), yHotspot: at(spot.1), hbmMask: mask, hbmColor: color });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(color.into());
        Ok(HCURSOR(made?.0))
    }
}

/// 縮放成 `size` 見方，BGRA，顏色沒有預乘透明度。
fn pixels(image: &[u8], size: u32) -> Result<Vec<u8>> {
    let (wic, frame) = render::decode(image)?;
    let mut pixels = vec![0; (size * size * 4) as usize];
    unsafe {
        // 預乘後再縮，透明邊緣才不會混進別的顏色
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&convert(&wic, &frame, &GUID_WICPixelFormat32bppPBGRA)?, size, size, WICBitmapInterpolationModeFant)?;
        convert(&wic, &scaler.cast()?, &GUID_WICPixelFormat32bppBGRA)?.CopyPixels(std::ptr::null(), size * 4, &mut pixels)?;
    }
    Ok(pixels)
}

fn convert(wic: &IWICImagingFactory, from: &IWICBitmapSource, format: &GUID) -> Result<IWICBitmapSource> {
    unsafe {
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(from, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        converter.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON};

    #[test]
    fn makes_cursors_for_every_scale() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for scale in [1.0, 1.25, 1.5, 3.0] {
            let treats = Treats::new(&Food::fish(), scale).unwrap();
            for cursor in [treats.food, treats.eaten.unwrap()] {
                let mut info = ICONINFO::default();
                unsafe { GetIconInfo(HICON(cursor.0), &mut info).unwrap() };
                let size = (SIZE * scale).round();
                assert_eq!((info.fIcon.as_bool(), info.xHotspot, info.yHotspot), (false, (size * MOUTH.0) as u32, (size * MOUTH.1) as u32));
                unsafe {
                    let _ = DeleteObject(info.hbmMask.into());
                    let _ = DeleteObject(info.hbmColor.into());
                }
            }
        }
        let plain = Treats::new(&Food { eaten: None, at: middle(), ..Food::fish() }, 1.0).unwrap();
        assert!(plain.eaten.is_none(), "沒有吃完的圖也能用");
        assert!(check(FISH).is_ok() && check(b"x").is_err());
        let (side, pixels) = (88, pixels(FISH, 88).unwrap());
        let alpha = |x: usize, y: usize| pixels[(y * side + x) * 4 + 3];
        assert_eq!((alpha(0, 87), alpha(44, 44)), (0, 255), "角落透明，魚身不透明");
        assert!(alpha((88.0 * MOUTH.0) as usize, (88.0 * MOUTH.1) as usize) > 200, "點擊的位置在魚嘴上");
    }
}
