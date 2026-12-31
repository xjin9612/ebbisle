//! 選檔案、選資料夾，以及用別的程式開啟檔案。

use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FORCESHOWHIDDEN, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName,
    SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, Result, w};

/// 請使用者選寵物檔；按取消就是 `None`，下面幾個也是。
pub fn pick_pet() -> Option<PathBuf> {
    pick_file(&t!("匯入寵物"), &t!("寵物（pet.json 或 zip）"), w!("pet.json;*.zip"))
}

pub fn pick_treat() -> Option<PathBuf> {
    pick_file(&t!("選食物的圖"), &t!("正方形、透明背景的圖（PNG 或 WebP）"), w!("*.png;*.webp"))
}

pub fn pick_backup() -> Option<PathBuf> {
    // 從留著原本設定的資料夾開始，要改回來時才找得到
    pick_from(&t!("匯入設定"), &t!("匯出的設定（zip 或 settings.json）"), w!("*.zip;*.json"), Some(&super::files::dir()))
}

fn pick_file(title: &str, kind: &str, pattern: PCWSTR) -> Option<PathBuf> {
    pick_from(title, kind, pattern, None)
}

fn pick_from(title: &str, kind: &str, pattern: PCWSTR, start: Option<&Path>) -> Option<PathBuf> {
    pick(|dialog| unsafe {
        dialog.SetTitle(&HSTRING::from(title))?;
        if let Some(folder) = start.and_then(|start| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start), None).ok()) {
            dialog.SetFolder(&folder)?;
        }
        let kind = HSTRING::from(kind);
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: pattern }])
    })
}

/// 請使用者選一個位置存 zip；`name` 是預先填好的檔名。
pub fn save(title: &str, name: &str) -> Option<PathBuf> {
    let ask = || -> Result<PathBuf> {
        unsafe {
            let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetTitle(&HSTRING::from(title))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("zip"), pszSpec: w!("*.zip") }])?;
            dialog.SetDefaultExtension(w!("zip"))?;
            dialog.SetFileName(&HSTRING::from(name))?;
            dialog.Show(None)?;
            place(&dialog.GetResult()?)
        }
    };
    ask().ok()
}

fn place(item: &IShellItem) -> Result<PathBuf> {
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(PathBuf::from(path?))
    }
}

/// 請使用者選資料夾，從 `start` 開始找。
pub fn pick_folder(title: &str, start: &str) -> Option<PathBuf> {
    pick(|dialog| unsafe {
        dialog.SetTitle(&HSTRING::from(title))?;
        // 設定資料夾的名稱以 . 開頭，有些會被當成隱藏
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCESHOWHIDDEN)?;
        if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start), None) {
            dialog.SetFolder(&folder)?;
        }
        Ok(())
    })
}

fn pick(prepare: impl FnOnce(&IFileOpenDialog) -> Result<()>) -> Option<PathBuf> {
    let ask = || -> Result<PathBuf> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            prepare(&dialog)?;
            dialog.Show(None)?;
            place(&dialog.GetResult()?)
        }
    };
    ask().ok()
}

/// 開啟捷徑：程式、檔案、資料夾或網址。
pub fn launch(target: &str, arguments: &str) -> std::result::Result<(), String> {
    execute(&HSTRING::from(target), &HSTRING::from(arguments)).map_err(|_| t!("打不開 {target}", target = target))
}

/// 用 `program` 開啟；不指定就用預設的程式。打不開就記進日誌，回傳要給使用者看的話。
pub fn open(path: &Path, program: Option<&str>) -> std::result::Result<(), String> {
    let done = match program {
        Some(program) => execute(&HSTRING::from(program), &HSTRING::from(format!("\"{}\"", path.display()))),
        None => execute(&HSTRING::from(path), &HSTRING::new()),
    };
    done.map_err(|code| {
        super::files::log(&format!("打不開 {}（代碼 {code}）", path.display()));
        t!("打不開，請自己開啟：\n{path}", path = path.display())
    })
}

fn execute(file: &HSTRING, arguments: &HSTRING) -> std::result::Result<(), usize> {
    let done = unsafe { ShellExecuteW(None, w!("open"), file, arguments, PCWSTR::null(), SW_SHOWNORMAL) };
    // 小於等於 32 是錯誤碼
    match done.0 as usize {
        33.. => Ok(()),
        code => Err(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_the_file_is_when_it_cannot_be_opened() {
        let path = Path::new(r"C:\nowhere\ebbisle\report.txt");
        for program in [Some("ebbisle-no-such-program.exe"), None] {
            assert!(open(path, program).unwrap_err().contains(r"C:\nowhere\ebbisle\report.txt"));
        }
    }
}
