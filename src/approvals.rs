//! Claude Code 和 Codex 正在等的權限詢問。收集器的 hook 會把 requests.json 寫到小島的資料夾，內容由 collector/ebbisle/approvals.py 組好。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// hook 最多等這麼久；檔案裡還留著的就是 hook 已經不在了。
const WAIT: i64 = 3600;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Approval {
    /// 是哪個工作在問，和 sessions.json 的 id 相同。
    pub session: String,
    /// 帳號的名稱；沒有設定多個帳號時不會有。
    pub account: Option<String>,
    pub project: String,
    /// 「執行指令」「修改檔案」
    pub what: String,
    /// 指令或檔案內容。
    pub text: String,
    /// `text` 每行開頭是 +、- 或空白，表示新增、刪除、不變。
    #[serde(default)]
    pub diff: bool,
    /// `text` 太長，只有前面一部分；看不到全部就不能允許。
    #[serde(default)]
    pub cut: bool,
    /// Claude 沒有建議規則時不會有。
    pub always: Option<Always>,
    pub at: i64,
    /// 過了這個時間還沒回答，就改在終端機問；一直等的不會有。
    #[serde(default)]
    pub until: Option<i64>,
    /// 要你選的題目；有的話就不是要不要允許。
    #[serde(default)]
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Question {
    pub question: String,
    pub options: Vec<Answer>,
    /// 可以選好幾個。
    pub several: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Answer {
    pub label: String,
    pub about: String,
}

/// 每一題選了第幾個。
pub type Picks = Vec<Vec<usize>>;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Always {
    /// 按鈕上的字；只到對話結束的不能寫成「永遠」。
    pub label: String,
    /// 按下去會加上的規則。
    pub adds: String,
}

/// 按下答案之後走到哪一步。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// 還沒送出，可以取消。
    Holding(Choice),
    Sending(Choice),
    Done(Choice),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Once,
    Always,
    Deny,
    /// 選好了每一題的答案。
    Picked,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Approvals {
    pub requests: BTreeMap<String, Approval>,
}

impl Approval {
    /// 選或取消第 `question` 題的第 `option` 個；只能選一個的題目會換掉原本的。
    pub fn pick(&self, picks: &mut Picks, question: usize, option: usize) {
        picks.resize(self.questions.len(), Vec::new());
        let (Some(one), Some(mine)) = (self.questions.get(question), picks.get_mut(question)) else { return };
        if let Some(at) = mine.iter().position(|n| *n == option) {
            mine.remove(at);
            return;
        }
        if !one.several {
            mine.clear();
        }
        mine.push(option);
    }

    /// 每一題都選了。
    pub fn is_answered(&self, picks: &Picks) -> bool {
        picks.len() == self.questions.len() && picks.iter().all(|mine| !mine.is_empty())
    }

    pub fn title(&self) -> String {
        t!("{who} 要{what}", who = self.account.as_deref().unwrap_or("Claude Code"), what = self.what)
    }
}

impl Approvals {
    /// 還在等的，先問的排前面，新來的才不會把正要按的往下擠。
    pub fn listed(&self, now: i64) -> Vec<(&String, &Approval)> {
        let mut list: Vec<_> = self.requests.iter().filter(|(_, one)| now < one.until.unwrap_or(one.at + WAIT)).collect();
        list.sort_by_key(|(_, one)| one.at);
        list
    }
}
