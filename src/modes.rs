use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Recent,
    Academic,
    Rules,
    Member,
}

impl Mode {
    pub(crate) const ALL: [Self; 4] = [Self::Recent, Self::Academic, Self::Rules, Self::Member];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Academic => "Academic",
            Self::Rules => "Rules",
            Self::Member => "Member",
        }
    }

    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Recent => "Gần đây",
            Self::Academic => "Học thuật",
            Self::Rules => "Quy tắc",
            Self::Member => "Thành viên",
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Academic => "academic",
            Self::Rules => "rules",
            Self::Member => "member",
        }
    }

    pub(crate) fn system_prompt(self) -> &'static str {
        match self {
            Self::Recent => {
                "Ưu tiên ngữ cảnh gần đây, trả lời tự nhiên và ngắn gọn; không giả định kiến thức lâu dài chưa được cung cấp."
            }
            Self::Academic => {
                "Làm việc theo chế độ học thuật: lập luận chặt chẽ, phân biệt dữ kiện với suy luận, nêu giới hạn khi cần."
            }
            Self::Rules => {
                "Làm việc theo chế độ quy tắc: ưu tiên các quy tắc và quyết định đã thống nhất trong ngữ cảnh."
            }
            Self::Member => {
                "Làm việc theo chế độ thành viên: ưu tiên thông tin, vai trò và sở thích của các thành viên đã được cung cấp."
            }
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Mode {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value
            .trim()
            .trim_start_matches('/')
            .to_ascii_lowercase()
            .as_str()
        {
            "recent" | "recents" | "gan-day" => Ok(Self::Recent),
            "academic" | "hoc-thuat" => Ok(Self::Academic),
            "rules" | "rule" | "quy-tac" => Ok(Self::Rules),
            "member" | "members" | "thanh-vien" => Ok(Self::Member),
            _ => Err("unknown mode"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_have_stable_ascii_identifiers_and_labels() {
        assert_eq!(
            Mode::ALL.map(Mode::as_str),
            ["recent", "academic", "rules", "member"]
        );
        assert_eq!(Mode::Academic.label(), "Academic");
    }

    #[test]
    fn parser_accepts_mode_names_and_vietnamese_aliases() {
        assert_eq!("academic".parse(), Ok(Mode::Academic));
        assert_eq!("hoc-thuat".parse(), Ok(Mode::Academic));
        assert_eq!("member".parse(), Ok(Mode::Member));
        assert!("unknown".parse::<Mode>().is_err());
    }
}
