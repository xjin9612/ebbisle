//! 只做需要的那部分 zip：取出幾個檔案，和把幾個檔案包成一份。

/// zip 裡的一個檔案。
pub struct Entry {
    pub name: String,
    deflated: bool,
    packed: usize,
    size: usize,
    at: usize,
}

fn number(zip: &[u8], at: usize, bytes: usize) -> Option<usize> {
    Some(zip.get(at..at.checked_add(bytes)?)?.iter().rev().fold(0, |sum, b| sum << 8 | usize::from(*b)))
}

/// 讀 zip 結尾的目錄。加密或用了其他壓縮法的檔案略過。
pub fn entries(zip: &[u8]) -> Option<Vec<Entry>> {
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut at = number(zip, end + 16, 4)?;
    let mut found = Vec::new();
    for _ in 0..number(zip, end + 10, 2)? {
        if zip.get(at..at + 4)? != b"PK\x01\x02" {
            return None;
        }
        let (flags, method) = (number(zip, at + 8, 2)?, number(zip, at + 10, 2)?);
        let (name, extra, comment) = (number(zip, at + 28, 2)?, number(zip, at + 30, 2)?, number(zip, at + 32, 2)?);
        if flags & 1 == 0 && matches!(method, 0 | 8) {
            found.push(Entry {
                name: String::from_utf8_lossy(zip.get(at + 46..at + 46 + name)?).replace('\\', "/"),
                deflated: method == 8,
                packed: number(zip, at + 20, 4)?,
                size: number(zip, at + 24, 4)?,
                at: number(zip, at + 42, 4)?,
            });
        }
        at += 46 + name + extra + comment;
    }
    Some(found)
}

impl Entry {
    pub fn is_over(&self, limit: usize) -> bool {
        self.size > limit
    }

    /// 解開後超過 `limit` 就放棄，不相信目錄裡寫的大小。
    pub fn read(&self, zip: &[u8], limit: usize) -> Option<Vec<u8>> {
        let start = self.at + 30 + number(zip, self.at + 26, 2)? + number(zip, self.at + 28, 2)?;
        let packed = zip.get(start..start.checked_add(self.packed)?)?;
        if self.deflated {
            return miniz_oxide::inflate::decompress_to_vec_with_limit(packed, limit).ok();
        }
        (packed.len() <= limit).then(|| packed.to_vec())
    }
}

/// 不壓縮：裡面幾乎都是壓過的圖。
pub fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    write(files.iter().map(|(name, data)| (name.as_str(), data.as_slice(), None)))
}

/// 每個檔案是名稱、內容，和壓縮過的內容（沒有就照原樣放）。
fn write<'a>(files: impl Iterator<Item = (&'a str, &'a [u8], Option<Vec<u8>>)>) -> Vec<u8> {
    const VERSION: u16 = 20;
    /// 名稱是 UTF-8。
    const UTF8: u16 = 1 << 11;
    /// 1980-01-01；這個格式最早的日期。
    const DATE: u16 = 1 << 5 | 1;
    let (mut out, mut list, mut count) = (Vec::new(), Vec::new(), 0u16);
    for (name, data, packed) in files {
        let method: u16 = if packed.is_some() { 8 } else { 0 };
        let body = packed.as_deref().unwrap_or(data);
        let mut head = Vec::new();
        for n in [VERSION, UTF8, method, 0, DATE] {
            head.extend(n.to_le_bytes());
        }
        for n in [checksum(data), body.len() as u32, data.len() as u32] {
            head.extend(n.to_le_bytes());
        }
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(body);
        list.extend(b"PK\x01\x02");
        list.extend(VERSION.to_le_bytes());
        list.extend(&head);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
        count += 1;
    }
    let start = out.len() as u32;
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// zip 用的 CRC-32。
fn checksum(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |sum, byte| (0..8).fold(sum ^ u32::from(*byte), |sum, _| if sum & 1 == 1 { sum >> 1 ^ 0xEDB8_8320 } else { sum >> 1 }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// 能壓縮就壓縮，和一般的 zip 程式一樣。
    pub fn deflated(files: &[(&str, &[u8])]) -> Vec<u8> {
        write(files.iter().map(|(name, data)| {
            let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
            (*name, *data, (packed.len() < data.len()).then_some(packed))
        }))
    }

    #[test]
    fn reads_back_what_it_packed() {
        let files = [("settings.json".to_string(), b"{}".to_vec()), ("pet/圖.png".to_string(), vec![7; 5000])];
        let zip = pack(&files);
        let back: Vec<_> = entries(&zip).unwrap().iter().map(|one| (one.name.clone(), one.read(&zip, 5000).unwrap())).collect();
        assert_eq!(back, files);
        assert!(entries(&zip).unwrap()[1].read(&zip, 4999).is_none());
        assert_eq!(checksum(b"123456789"), 0xCBF4_3926, "公開的檢查值");
    }
}
