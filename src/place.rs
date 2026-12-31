//! 小島出現在哪個螢幕、靠哪一邊。

use serde::{Deserialize, Serialize};

pub const MAIN: &str = "main";
pub const MOUSE: &str = "mouse";
/// 靠邊時，面板離螢幕邊緣多遠。
const EDGE: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    #[default]
    Center,
    Right,
}

/// 小島的位置
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// `main` 是主螢幕，`mouse` 跟著滑鼠，其他是 Windows 給那個螢幕的代號。
    pub screen: String,
    pub side: Side,
}

impl Default for Place {
    fn default() -> Self {
        Self { screen: MAIN.into(), side: Side::Center }
    }
}

/// 一個螢幕；範圍是實體像素，左上角可能是負的。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    pub id: String,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub main: bool,
    pub scale: f32,
}

impl Screen {
    fn holds(&self, (x, y): (i32, i32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }
}

impl Place {
    /// 該在哪個螢幕。選的那個拔掉了，或滑鼠不知道在哪，就用主螢幕。
    pub fn screen<'a>(&self, screens: &'a [Screen], mouse: Option<(i32, i32)>) -> Option<&'a Screen> {
        let wanted = screens.iter().find(|one| match self.screen.as_str() {
            MAIN => one.main,
            MOUSE => mouse.is_some_and(|at| one.holds(at)),
            id => one.id == id,
        });
        wanted.or_else(|| screens.iter().find(|one| one.main)).or(screens.first())
    }

    /// 寬 `frame` 的視窗左邊在哪；`panel` 是裡面看得到的部分，置中在視窗裡。單位都是 DIP。
    pub fn left(&self, screen: &Screen, frame: f32, panel: f32) -> i32 {
        let px = |dip: f32| (dip * screen.scale) as i32;
        let around = (frame - panel) / 2.0;
        match self.side {
            Side::Left => screen.left + px(EDGE - around),
            Side::Center => (screen.left + screen.right - px(frame)) / 2,
            Side::Right => screen.right - px(frame) + px(around - EDGE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> [Screen; 2] {
        let left = Screen { id: "a".into(), left: -1920, top: 0, right: 0, bottom: 1080, main: false, scale: 1.0 };
        [left, Screen { id: "b".into(), left: 0, top: 0, right: 3840, bottom: 2160, main: true, scale: 2.0 }]
    }

    #[test]
    fn falls_back_to_the_main_screen() {
        let screens = screens();
        let on = |screen: &str, mouse| Place { screen: screen.into(), ..Default::default() }.screen(&screens, mouse).unwrap().id.clone();
        assert_eq!([on(MAIN, None), on("a", None), on("gone", None)], ["b", "a", "b"]);
        assert_eq!([on(MOUSE, Some((-5, 5))), on(MOUSE, Some((5, 5))), on(MOUSE, Some((-5, 5000))), on(MOUSE, None)], ["a", "b", "b", "b"]);
        assert_eq!(Place::default().screen(&[], None), None);
    }

    #[test]
    fn the_panel_stays_on_its_screen() {
        for screen in screens() {
            for (side, gap) in [(Side::Left, Some(EDGE)), (Side::Center, None), (Side::Right, Some(EDGE))] {
                let place = Place { side, ..Default::default() };
                let left = place.left(&screen, 580.0, 540.0) + (20.0 * screen.scale) as i32;
                let right = left + (540.0 * screen.scale) as i32;
                assert!(left >= screen.left && right <= screen.right, "{side:?} {left} {right}");
                let near = if side == Side::Left { left - screen.left } else { screen.right - right };
                assert!(gap.is_none_or(|gap| near == (gap * screen.scale) as i32), "{side:?} {near}");
            }
        }
    }
}
