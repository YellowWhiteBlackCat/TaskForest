//! Structured compound process query model, row snapshot and evaluation.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::core::process::{ProcessItem, ProcessLiveKey, ProcessStatusKind};

pub const MAX_QUERY_TEXT_CHARS: usize = 4_096;
pub const MAX_QUERY_TERMS: usize = 64;
pub const MAX_QUERY_NESTING: usize = 8;
pub const MAX_QUERY_SET_VALUES: usize = 32;
pub const MAX_QUERY_VALUE_CHARS: usize = 256;
pub const MAX_QUERY_RESULT_LIMIT: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessRowKind {
    Process,
    ApplicationGroup,
    RootGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessQueryField {
    Pid,
    Name,
    Path,
    Cmdline,
    User,
    Status,
    Label,
    Port,
    Container,
    Cpu,
    Memory,
    Threads,
    Fds,
}

const FIELD_SPECS: [(ProcessQueryField, &str, u8); 13] = [
    (ProcessQueryField::Pid, "pid", 1),
    (ProcessQueryField::Name, "name", 0),
    (ProcessQueryField::Path, "path", 0),
    (ProcessQueryField::Cmdline, "cmdline", 0),
    (ProcessQueryField::User, "user", 0),
    (ProcessQueryField::Status, "status", 0),
    (ProcessQueryField::Label, "label", 0),
    (ProcessQueryField::Port, "port", 1),
    (ProcessQueryField::Container, "container", 0),
    (ProcessQueryField::Cpu, "cpu", 2),
    (ProcessQueryField::Memory, "memory", 1),
    (ProcessQueryField::Threads, "threads", 1),
    (ProcessQueryField::Fds, "fds", 1),
];

impl ProcessQueryField {
    pub(super) fn parse(text: &str) -> Option<Self> {
        FIELD_SPECS
            .iter()
            .find(|(_, name, _)| name.eq_ignore_ascii_case(text))
            .map(|(field, _, _)| *field)
    }

    pub(super) fn as_str(self) -> &'static str {
        FIELD_SPECS
            .iter()
            .find(|(field, _, _)| *field == self)
            .map_or("", |(_, name, _)| *name)
    }

    pub(super) fn kind(self) -> u8 {
        FIELD_SPECS
            .iter()
            .find(|(field, _, _)| *field == self)
            .map_or(0, |(_, _, kind)| *kind)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum QueryNumber {
    Integer(#[serde(with = "i128_string")] i128),
    Real(f64),
}

mod i128_string {
    use serde::de::{self, Visitor};
    use serde::{Deserializer, Serializer};

    pub fn serialize<S>(value: &i128, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<i128, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct I128StringVisitor;

        impl Visitor<'_> for I128StringVisitor {
            type Value = i128;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(formatter, "a signed integer in the range i128")
            }

            fn visit_i64<E>(self, value: i64) -> Result<i128, E> {
                Ok(i128::from(value))
            }

            fn visit_u64<E>(self, value: u64) -> Result<i128, E> {
                Ok(i128::from(value))
            }

            fn visit_str<E>(self, value: &str) -> Result<i128, E>
            where
                E: de::Error,
            {
                value.parse::<i128>().map_err(de::Error::custom)
            }
        }

        deserializer.deserialize_any(I128StringVisitor)
    }
}

impl QueryNumber {
    pub(super) fn compare(self, other: Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Integer(left), Self::Integer(right)) => Some(left.cmp(&right)),
            (Self::Real(left), Self::Real(right)) => left.partial_cmp(&right),
            _ => None,
        }
    }

    pub(super) fn render(self) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Real(value) => format!("{value}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum QueryLiteral {
    Text(String),
    Number(QueryNumber),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Contains,
}

impl QueryOp {
    pub(super) fn symbol(self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Contains => "~",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProcessQueryPredicate {
    Identity {
        key: ProcessLiveKey,
    },
    Text {
        field: ProcessQueryField,
        op: QueryOp,
        value: String,
    },
    Number {
        field: ProcessQueryField,
        op: QueryOp,
        value: QueryNumber,
    },
    Range {
        field: ProcessQueryField,
        lower: QueryNumber,
        upper: QueryNumber,
    },
    Set {
        field: ProcessQueryField,
        negated: bool,
        values: Vec<QueryLiteral>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProcessQuery {
    Predicate { predicate: ProcessQueryPredicate },
    And { terms: Vec<ProcessQuery> },
    Or { terms: Vec<ProcessQuery> },
    Not { term: Box<ProcessQuery> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProcessQueryError {
    Syntax { message: String },
    UnknownField { field: String },
    InvalidValue { field: String, value: String },
    InvalidOperator { field: String, operator: String },
    InvalidStatus { value: String },
    InvalidRange { field: String },
    EmptySet,
    TypeMismatch { field: String },
    InvalidArity { terms: usize },
    TooManyTerms { count: usize, maximum: usize },
    TooManySetValues { count: usize, maximum: usize },
    NestingTooDeep { depth: usize, maximum: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessRowSnapshot {
    pub row_kind: ProcessRowKind,
    pub pid: u32,
    pub identity: Option<ProcessLiveKey>,
    pub name: String,
    pub path: Option<String>,
    pub cmdline: Option<String>,
    pub user: Option<String>,
    pub status: Option<ProcessStatusKind>,
    pub labels: Vec<String>,
    pub ports: Option<Vec<u16>>,
    pub container: Option<String>,
    pub start_time_secs: u64,
    pub cpu_percent: Option<f32>,
    pub memory_bytes: Option<u64>,
    pub threads: Option<u32>,
    pub fds: Option<u32>,
    pub nice: Option<i32>,
    pub affinity_cores: Option<Vec<u32>>,
    pub frozen: Option<bool>,
}

impl ProcessRowSnapshot {
    pub fn from_process(item: &ProcessItem) -> Self {
        Self {
            row_kind: ProcessRowKind::Process,
            pid: item.pid,
            identity: item.current_live_key(),
            name: item.name.clone(),
            path: item
                .current_exe_path()
                .and_then(|path| path.to_str().map(str::to_owned)),
            cmdline: Some(item.cmdline.clone()),
            user: item.current_user(),
            status: (!item.status.trim().is_empty()).then(|| item.status_kind()),
            labels: Vec::new(),
            ports: None,
            container: item.current_container_metadata().and_then(|metadata| {
                metadata.name.clone().or_else(|| {
                    (!metadata.container_id.is_empty()).then(|| metadata.container_id.clone())
                })
            }),
            start_time_secs: item.current_start_time_secs().unwrap_or(0),
            cpu_percent: item.current_cpu_percentage(),
            memory_bytes: item.current_memory_bytes(),
            threads: item.current_threads(),
            fds: item.current_fds(),
            nice: item.current_nice(),
            affinity_cores: None,
            frozen: None,
        }
    }

    pub fn group_row(kind: ProcessRowKind, pid: u32, name: impl Into<String>) -> Self {
        Self {
            row_kind: kind,
            pid,
            identity: None,
            name: name.into(),
            path: None,
            cmdline: None,
            user: None,
            status: None,
            labels: Vec::new(),
            ports: None,
            container: None,
            start_time_secs: 0,
            cpu_percent: None,
            memory_bytes: None,
            threads: None,
            fds: None,
            nice: None,
            affinity_cores: None,
            frozen: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryMatch {
    Matched,
    NotMatched,
    Unknown,
}

impl QueryMatch {
    pub(super) fn from_bool(value: bool) -> Self {
        if value {
            Self::Matched
        } else {
            Self::NotMatched
        }
    }

    pub(super) fn not(self) -> Self {
        match self {
            Self::Matched => Self::NotMatched,
            Self::NotMatched => Self::Matched,
            Self::Unknown => Self::Unknown,
        }
    }

    pub(super) fn and(self, other: Self) -> Self {
        if self == Self::NotMatched || other == Self::NotMatched {
            Self::NotMatched
        } else if self == Self::Unknown || other == Self::Unknown {
            Self::Unknown
        } else {
            Self::Matched
        }
    }

    pub(super) fn or(self, other: Self) -> Self {
        if self == Self::Matched || other == Self::Matched {
            Self::Matched
        } else if self == Self::Unknown || other == Self::Unknown {
            Self::Unknown
        } else {
            Self::NotMatched
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessQueryResult {
    pub rows: Vec<ProcessRowSnapshot>,
    pub total_matches: usize,
    pub truncated: bool,
}

pub(super) fn status_from_text(text: &str) -> Option<ProcessStatusKind> {
    match text.trim().to_ascii_lowercase().as_str() {
        "running" | "r" => Some(ProcessStatusKind::Running),
        "sleeping" | "s" => Some(ProcessStatusKind::Sleeping),
        "uninterruptible" | "d" => Some(ProcessStatusKind::Uninterruptible),
        "stopped" | "t" => Some(ProcessStatusKind::Stopped),
        "zombie" | "z" => Some(ProcessStatusKind::Zombie),
        "other" => Some(ProcessStatusKind::Other),
        _ => None,
    }
}

pub(super) fn status_name(kind: ProcessStatusKind) -> &'static str {
    match kind {
        ProcessStatusKind::Running => "running",
        ProcessStatusKind::Sleeping => "sleeping",
        ProcessStatusKind::Uninterruptible => "uninterruptible",
        ProcessStatusKind::Stopped => "stopped",
        ProcessStatusKind::Zombie => "zombie",
        ProcessStatusKind::Other => "other",
    }
}
