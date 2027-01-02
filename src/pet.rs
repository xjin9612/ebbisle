//! 寵物：現在該演哪一種狀態，以及 spritesheet 的格式和匯入檢查。
//!
//! 格式說明見 docs/pets.md。圖檔的前 9 列和 Codex 的寵物相同，所以它的寵物可以直接用。

use crate::scene::Data;
use crate::sessions::State;
use crate::zip::entries;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// spritesheet 每一格的大小（像素）。
pub const CELL: (u32, u32) = (192, 208);
pub const COLUMNS: u32 = 8;
/// 顯示在螢幕上的大小（DIP）。
pub const SIZE: (f32, f32) = (120.0, 130.0);
const CODEX_ROWS: u32 = 9;
const MAX_ROWS: u32 = 48;
const MAX_FRAMES: usize = 32;
const FRAME_MS: std::ops::RangeInclusive<u32> = 20..=10_000;
const MAX_MANIFEST: usize = 64 * 1024;
pub const MAX_IMAGE: usize = 16 * 1024 * 1024;
pub const MAX_TREAT: usize = 4 * 1024 * 1024;
/// 食物的圖，邊長幾像素。
const TREAT_SIDE: std::ops::RangeInclusive<u32> = 32..=1024;

const BUSY: usize = 3;
const SWAMPED: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mood {
    Idle,
    Running,
    Busy,
    Waiting,
    Swamped,
    Stuck,
    Sleep,
    Low,
    Empty,
    Offline,
    Done,
    Reset,
    Hurry,
    Poke,
}

/// 照資料看，寵物平時該是什麼樣子。做完、重置這類只演一次的，由提醒決定。
pub fn mood(data: &Data, now: i64) -> Mood {
    let list = data.sessions.shown(now);
    let count = |test: &dyn Fn(&&&crate::sessions::Session) -> bool| list.iter().filter(test).count();
    let waiting = count(&|s| s.is_urgent(now));
    let running = count(&|s| s.state == State::Running && !s.is_quiet(now));
    let tightest = data.usage.tightest(now);
    match () {
        _ if waiting >= SWAMPED => Mood::Swamped,
        _ if data.sessions.needs_you(now) => Mood::Waiting,
        _ if running >= BUSY => Mood::Busy,
        _ if running > 0 => Mood::Running,
        _ if count(&|s| s.is_quiet(now)) > 0 => Mood::Stuck,
        _ if data.notice.is_some() => Mood::Offline,
        _ => match tightest {
            Some((_, w)) if w.remaining() == Some(0.0) => Mood::Empty,
            Some((p, w)) if w.is_tight(w.read_at(p).unwrap_or(now), now) => Mood::Low,
            _ if list.is_empty() => Mood::Sleep,
            _ => Mood::Idle,
        },
    }
}

impl Mood {
    /// 整隻左右擺盪的角度，和來回一次的毫秒數。
    pub fn swing(self) -> (f32, i64) {
        match self {
            Self::Done | Self::Reset => (8.0, 1700),
            Self::Poke => (5.0, 1300),
            Self::Waiting => (3.5, 2100),
            Self::Low | Self::Empty | Self::Stuck | Self::Sleep => (1.5, 6500),
            Self::Running | Self::Busy | Self::Swamped | Self::Hurry => (1.0, 4000),
            Self::Idle | Self::Offline => (3.0, 4200),
        }
    }

    /// Codex 的寵物只有 9 種動作，用最接近的代替：列、影格數、每格毫秒、最後一格毫秒。
    fn codex(self) -> Clip {
        let (row, frames, each, last) = match self {
            Self::Idle => return Clip { row: 0, ms: vec![280, 110, 110, 140, 140, 320] },
            Self::Sleep => return Clip { row: 0, ms: vec![840, 330, 330, 420, 420, 960] },
            Self::Busy => (1, 8, 120, 220),
            Self::Swamped | Self::Hurry | Self::Poke => (3, 4, 140, 280),
            Self::Done | Self::Reset => (4, 5, 140, 280),
            Self::Low | Self::Empty | Self::Offline => (5, 8, 140, 240),
            Self::Waiting => (6, 6, 150, 260),
            Self::Running => (7, 6, 120, 220),
            Self::Stuck => (8, 6, 150, 280),
        };
        let mut ms = vec![each; frames];
        ms[frames - 1] = last;
        Clip { row, ms }
    }
}

/// 一段循環動畫：從 `row` 的第一格開始，超過 8 格就接到下一列。
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub row: u32,
    pub ms: Vec<u32>,
}

impl Clip {
    pub fn rows(&self) -> u32 {
        (self.ms.len() as u32).div_ceil(COLUMNS)
    }
}

#[derive(Clone, Debug)]
pub struct Pet {
    pub id: String,
    pub name: String,
    /// 圖檔名稱，和 pet.json 放在一起。
    pub image: String,
    /// 自己畫了繩子之類的東西；沒有的話，小島會幫牠加一個鞦韆。
    pub hanging: bool,
    /// 自己帶的食物。
    pub treat: Option<Treat>,
    clips: Vec<Act>,
}

/// 滑鼠移到寵物上時變成的食物；圖檔和 pet.json 放在一起。
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Treat {
    pub image: String,
    /// 吃完剩下的樣子；沒有就變回一般的游標。
    pub eaten: Option<String>,
    /// 點擊的位置在圖上的哪裡，0 到 1。
    #[serde(default = "middle")]
    pub at: (f32, f32),
}

pub fn middle() -> (f32, f32) {
    (0.5, 0.5)
}

pub fn check_treat((width, height): (u32, u32)) -> Result<(), String> {
    if width == height && TREAT_SIDE.contains(&width) {
        return Ok(());
    }
    Err(t!(
        "食物的圖是 {width}×{height}，要是正方形，邊長 {least} 到 {most}",
        width = width,
        height = height,
        least = TREAT_SIDE.start(),
        most = TREAT_SIDE.end()
    ))
}

/// 一種狀態的動畫，和什麼時候才用。
#[derive(Clone, Debug)]
struct Act {
    mood: Mood,
    /// 剩餘額度在這個百分比以下。
    below: Option<f64>,
    /// 介面是這種語言。
    language: Option<String>,
    clip: Clip,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: String,
    display_name: Option<String>,
    spritesheet_path: String,
    #[serde(default)]
    ebbisle: Extra,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Extra {
    hanging: bool,
    treat: Option<Treat>,
    states: BTreeMap<String, Raw>,
}

#[derive(Deserialize)]
struct Raw {
    row: u32,
    frames: Option<usize>,
    ms: Timing,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Timing {
    Each(u32),
    All(Vec<u32>),
}

impl Pet {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_MANIFEST {
            return Err(t!("pet.json 太大"));
        }
        let raw: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|error| t!("看不懂 pet.json：{error}", error = error))?;
        let id: String = raw.id.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).take(40).collect();
        if id.is_empty() {
            return Err(t!("pet.json 的 id 要有英文、數字或中文"));
        }
        let image = raw.spritesheet_path.trim_start_matches("./").to_string();
        if !is_beside(&image) {
            return Err(t!("spritesheetPath 要是同一個資料夾裡的 .png 或 .webp"));
        }
        let treat = raw.ebbisle.treat;
        if let Some(treat) = &treat {
            if !std::iter::once(&treat.image).chain(&treat.eaten).all(|name| is_beside(name)) {
                return Err(t!("treat 的圖要是同一個資料夾裡的 .png 或 .webp"));
            }
            if ![treat.at.0, treat.at.1].iter().all(|part| (0.0..=1.0).contains(part)) {
                return Err(t!("treat 的 at 要是兩個 0 到 1 的數字"));
            }
        }
        let clips = raw.ebbisle.states.iter().map(|(key, raw)| act(key, raw)).collect::<Result<_, _>>()?;
        let name = raw.display_name.unwrap_or_default().trim().chars().take(20).collect::<String>();
        Ok(Self { name: if name.is_empty() { id.clone() } else { name }, id, image, hanging: raw.ebbisle.hanging, treat, clips })
    }

    /// 和 pet.json 放在一起的檔案，spritesheet 排第一。
    pub fn files(&self) -> Vec<&str> {
        let treat = self.treat.iter().flat_map(|treat| std::iter::once(&treat.image).chain(&treat.eaten));
        std::iter::once(&self.image).chain(treat).map(String::as_str).collect()
    }

    /// 圖檔的尺寸對不對，pet.json 寫的列是不是都在圖裡。
    pub fn check(&self, (width, height): (u32, u32)) -> Result<(), String> {
        let rows = height / CELL.1;
        if width != CELL.0 * COLUMNS || height % CELL.1 != 0 || !(CODEX_ROWS..=MAX_ROWS).contains(&rows) {
            return Err(t!(
                "圖檔是 {width}×{height}，要是寬 {column}、高 {row} 的倍數，至少 {least} 列、最多 {most} 列",
                width = width,
                height = height,
                column = CELL.0 * COLUMNS,
                row = CELL.1,
                least = CODEX_ROWS,
                most = MAX_ROWS
            ));
        }
        match self.clips.iter().find(|act| act.clip.row + act.clip.rows() > rows) {
            Some(Act { mood, clip, .. }) => {
                Err(t!("{mood} 用到第 {used} 列，但圖檔只有 {rows} 列", mood = format!("{mood:?}"), used = clip.row + clip.rows(), rows = rows))
            }
            None => Ok(()),
        }
    }

    /// `left` 是最吃緊那項額度剩下的百分比。有這種 `language` 專用的就優先用。
    pub fn clip(&self, mood: Mood, left: Option<f64>, language: Option<&str>) -> Clip {
        let fits = |act: &&Act| {
            act.mood == mood && act.below.is_none_or(|b| left.is_some_and(|left| left <= b)) && (act.language.is_none() || act.language.as_deref() == language)
        };
        let rank = |act: &Act| (act.language.is_none(), act.below.unwrap_or(f64::MAX));
        self.clips
            .iter()
            .filter(fits)
            .min_by(|a, b| rank(a).partial_cmp(&rank(b)).unwrap_or(std::cmp::Ordering::Equal))
            .map_or_else(|| mood.codex(), |act| act.clip.clone())
    }
}

/// 是不是同一個資料夾裡的圖檔。會被複製到寵物資料夾，不能指到別的地方去。
fn is_beside(name: &str) -> bool {
    let lower = name.to_lowercase();
    !name.contains(['/', '\\', ':']) && (lower.ends_with(".png") || lower.ends_with(".webp"))
}

/// `key` 是「狀態」，後面可以接「@百分比」和「:語言」。
fn act(key: &str, raw: &Raw) -> Result<Act, String> {
    let (rest, language) = key.split_once(':').map_or((key, None), |(rest, language)| (rest, Some(language.to_string())));
    let (name, below) = rest.split_once('@').map_or((rest, None), |(name, below)| (name, Some(below)));
    let mood = serde_json::from_value(name.into()).map_err(|_| t!("pet.json 有不認得的狀態「{key}」", key = key))?;
    let below = below.map(|b| b.parse::<f64>().ok().filter(|b| (0.0..=100.0).contains(b)).ok_or(t!("「{key}」@ 後面要是 0 到 100", key = key))).transpose()?;
    let ms = match &raw.ms {
        Timing::Each(ms) => vec![*ms; raw.frames.unwrap_or(COLUMNS as usize).min(MAX_FRAMES + 1)],
        Timing::All(all) => all.clone(),
    };
    if ms.is_empty() || ms.len() > MAX_FRAMES || raw.frames.is_some_and(|n| n != ms.len()) {
        return Err(t!("「{key}」的影格數要是 1 到 {most}，並和 ms 的個數一致", key = key, most = MAX_FRAMES));
    }
    if ms.iter().any(|ms| !FRAME_MS.contains(ms)) || raw.row >= MAX_ROWS {
        return Err(t!("「{key}」的 row 或 ms 超出範圍", key = key));
    }
    Ok(Act { mood, below, language, clip: Clip { row: raw.row, ms } })
}

/// 一隻寵物的全部檔案。
pub struct Bundle {
    pub pet: Pet,
    /// pet.json 原本的內容。
    pub text: String,
    /// 順序和 `Pet::files` 相同。
    pub files: Vec<Vec<u8>>,
}

/// 從 zip 取出 pet.json 和它用到的圖，不解開其他東西。
pub fn unzip(zip: &[u8]) -> Result<Bundle, String> {
    let broken = || t!("zip 檔壞了，或是不支援的格式");
    let list = entries(zip).ok_or_else(broken)?;
    let place = list.iter().filter(|f| f.name.rsplit('/').next() == Some("pet.json") && !f.name.starts_with("__MACOSX/")).min_by_key(|f| f.name.len());
    let place = place.ok_or(t!("zip 裡沒有 pet.json"))?;
    let text = String::from_utf8(place.read(zip, MAX_MANIFEST).ok_or_else(broken)?).map_err(|_| t!("pet.json 要用 UTF-8 存檔"))?;
    let pet = Pet::parse(&text)?;
    let read = |name: &str| {
        let path = format!("{}{name}", place.name.trim_end_matches("pet.json"));
        let image = list.iter().find(|f| f.name == path).ok_or(t!("zip 裡沒有 {image}", image = name))?;
        if image.is_over(MAX_IMAGE) { Err(too_big()) } else { image.read(zip, MAX_IMAGE).ok_or_else(broken) }
    };
    let files = pet.files().into_iter().map(read).collect::<Result<_, _>>()?;
    Ok(Bundle { pet, text, files })
}

pub fn too_big() -> String {
    t!("圖檔超過 16 MB")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{Session, Sessions};
    use crate::usage::tests::{NOW, sample};
    use crate::zip::tests::deflated as zip;

    const CAPTAIN: &str = include_str!("../assets/pets/captain/pet.json");
    const CODEX: &str = r#"{"id":"cat","displayName":"貓","description":"","spritesheetPath":"spritesheet.webp"}"#;

    fn with(states: &[(State, i64)]) -> Data {
        let one = |(i, (state, ago)): (usize, &(State, i64))| {
            let (at, state) = (NOW - ago, *state);
            (
                i.to_string(),
                Session {
                    tool: "claude".into(),
                    project: String::new(),
                    name: None,
                    state,
                    failure: None,
                    since: at,
                    turn_started: at,
                    seen: at,
                    account: None,
                    terminal: None,
                },
            )
        };
        Data { sessions: Sessions { sessions: states.iter().enumerate().map(one).collect(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn work_decides_first() {
        use State::*;
        let cases: [(&[(State, i64)], Mood); 8] = [
            (&[], Mood::Sleep),
            (&[(Done, 60)], Mood::Idle),
            (&[(Running, 60), (Done, 60)], Mood::Running),
            (&[(Running, 60), (Running, 60), (Running, 60)], Mood::Busy),
            (&[(Waiting, 60), (Running, 60)], Mood::Waiting),
            (&[(Waiting, 60), (Waiting, 60)], Mood::Swamped),
            (&[(Running, 45 * 60)], Mood::Stuck),
            (&[(Waiting, 5 * 3600)], Mood::Idle),
        ];
        for (states, expected) in cases {
            assert_eq!(mood(&with(states), NOW), expected, "{states:?}");
        }
    }

    #[test]
    fn then_the_limits() {
        let mut data = Data { usage: sample(), ..Default::default() };
        assert_eq!(mood(&data, NOW), Mood::Low);
        data.usage.providers.truncate(1);
        data.usage.providers[0].windows[0].used_percent = Some(100.0);
        assert_eq!(mood(&data, NOW), Mood::Empty);
        data.notice = Some("WSL 沒開".into());
        assert_eq!(mood(&data, NOW), Mood::Offline);
    }

    #[test]
    fn the_built_in_pet_has_every_state() {
        let pet = Pet::parse(CAPTAIN).unwrap();
        let size =
            include_bytes!("../assets/pets/captain/spritesheet.png")[16..24].chunks(4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).collect::<Vec<_>>();
        pet.check((size[0], size[1])).unwrap();
        assert!(pet.hanging);
        for name in "idle running busy waiting swamped stuck sleep low empty offline done reset hurry poke".split(' ') {
            let mood: Mood = serde_json::from_value(name.into()).unwrap();
            assert!(pet.clips.iter().any(|act| act.mood == mood && act.below.is_none() && act.language.is_none()), "{name}");
        }
    }

    #[test]
    fn the_ring_goes_flat_as_the_limit_runs_out() {
        let pet = Pet::parse(CAPTAIN).unwrap();
        let rows = [None, Some(80.0), Some(60.0), Some(31.0), Some(10.0)].map(|left| pet.clip(Mood::Idle, left, Some("en")).row);
        assert_eq!(rows, [0, 0, 2, 2, 4]);
    }

    #[test]
    fn signs_follow_the_language() {
        let pet = Pet::parse(CAPTAIN).unwrap();
        for mood in [Mood::Waiting, Mood::Reset, Mood::Hurry] {
            let rows = [None, Some("zh-TW"), Some("en")].map(|language| pet.clip(mood, Some(50.0), language).row);
            assert!(rows[0] == rows[1] && rows[1] != rows[2], "{mood:?} {rows:?}");
        }
    }

    #[test]
    fn codex_pets_work_as_they_are() {
        let pet = Pet::parse(CODEX).unwrap();
        pet.check((1536, 1872)).unwrap();
        pet.check((1536, 2288)).unwrap();
        assert_eq!(pet.clip(Mood::Reset, None, Some("en")), Clip { row: 4, ms: vec![140, 140, 140, 140, 280] });
        assert!(!pet.hanging);
    }

    #[test]
    fn says_what_is_wrong() {
        let states = |s: &str| CODEX.replace(r#""description":"""#, &format!(r#""ebbisle":{{"states":{{{s}}}}}"#));
        let treat = |s: &str| CODEX.replace(r#""description":"""#, &format!(r#""ebbisle":{{"treat":{s}}}"#));
        for (text, reason) in [
            ("{".to_string(), "看不懂"),
            (CODEX.replace("cat", "../"), "id"),
            (CODEX.replace("spritesheet.webp", "../a.png"), "同一個資料夾"),
            (CODEX.replace("spritesheet.webp", "a.exe"), ".png"),
            (treat(r#"{"image":"../a.png"}"#), "treat"),
            (treat(r#"{"image":"a.png","eaten":"a.exe"}"#), "treat"),
            (treat(r#"{"image":"a.png","at":[0.5,2]}"#), "0 到 1"),
            (states(r#""dance":{"row":9,"ms":100}"#), "dance"),
            (states(r#""idle@x":{"row":9,"ms":100}"#), "0 到 100"),
            (states(r#""idle":{"row":9,"ms":0}"#), "超出範圍"),
            (states(r#""idle":{"row":9,"frames":3,"ms":[100]}"#), "影格數"),
            (states(r#""idle":{"row":9,"frames":99999999999,"ms":100}"#), "影格數"),
        ] {
            let error = Pet::parse(&text).unwrap_err();
            assert!(error.contains(reason), "{error}");
        }
        let pet = Pet::parse(&states(r#""reset":{"row":9,"frames":16,"ms":100}"#)).unwrap();
        assert!(pet.check((1536, 208 * 10)).unwrap_err().contains("第 11 列"));
        assert!(pet.check((1000, 1000)).is_err());
        pet.check((1536, 208 * 11)).unwrap();
    }

    #[test]
    fn takes_only_what_it_needs_from_a_zip() {
        let image = vec![7; 5000];
        let good = zip(&[("__MACOSX/pet.json", b"x"), ("cat/readme.txt", b"hi"), ("cat/pet.json", CODEX.as_bytes()), ("cat/spritesheet.webp", &image)]);
        let found = unzip(&good).unwrap();
        assert_eq!((found.pet.name.as_str(), found.text.as_str(), &found.files), ("貓", CODEX, &vec![image.clone()]));
        let hungry = CODEX.replace(r#""description":"""#, r#""ebbisle":{"treat":{"image":"rice.png","eaten":"bowl.png"}}"#);
        let mut files: Vec<(&str, &[u8])> = vec![("pet.json", hungry.as_bytes()), ("spritesheet.webp", &image), ("rice.png", b"rice"), ("bowl.png", b"bowl")];
        let found = unzip(&zip(&files)).unwrap();
        assert_eq!(found.files, [image.as_slice(), b"rice", b"bowl"]);
        assert_eq!(found.pet.treat.unwrap().at, middle());
        files.pop();
        assert!(unzip(&zip(&files)).err().unwrap().contains("bowl.png"));
        assert!(unzip(&zip(&[("a.txt", b"")])).err().unwrap().contains("沒有 pet.json"));
        assert!(unzip(&zip(&[("pet.json", CODEX.as_bytes())])).err().unwrap().contains("spritesheet.webp"));
        let bomb = vec![0; MAX_IMAGE + 1];
        assert_eq!(unzip(&zip(&[("pet.json", CODEX.as_bytes()), ("spritesheet.webp", &bomb)])).err(), Some(too_big()));
        for cut in [0, 10, good.len() / 2, good.len() - 3] {
            assert!(unzip(&good[..cut]).is_err());
        }
    }
}
