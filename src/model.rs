//! Rows that sync to clients, and the operations clients send. The TypeScript
//! mirrors in `web/src/lib/gen` are generated from these with `cargo test`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;
use uuid::Uuid;

const GEN: &str = "../web/src/lib/gen/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = GEN)]
pub enum Unit {
    Day,
    Week,
    Month,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = GEN)]
pub enum RepeatMode {
    /// Next due date counts from the day the task was done.
    AfterDone,
    /// Next due date follows a calendar rule regardless of when it was done.
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct Repeat {
    pub every: u32,
    pub unit: Unit,
    pub mode: RepeatMode,
    /// Fixed weekly: ISO weekdays, 1 = Monday .. 7 = Sunday.
    #[serde(default)]
    pub weekdays: Vec<u8>,
    /// Fixed monthly: day of month, clamped to the month's last day.
    #[serde(default)]
    pub month_day: Option<u8>,
    /// Reference date that "every N" counts from for fixed schedules.
    pub anchor: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, TS)]
#[ts(export, export_to = GEN)]
pub struct Member {
    pub id: Uuid,
    pub name: String,
    #[ts(type = "number")]
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, TS)]
#[ts(export, export_to = GEN)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub note: String,
    #[sqlx(json(nullable))]
    pub repeat: Option<Repeat>,
    /// None with no repeat means "someday".
    pub due_date: Option<NaiveDate>,
    /// Set once a one-off task is done.
    pub done_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub deleted: bool,
    #[ts(type = "number")]
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, TS)]
#[ts(export, export_to = GEN)]
pub struct Completion {
    pub id: Uuid,
    pub task_id: Uuid,
    pub member_id: Option<Uuid>,
    pub done_on: NaiveDate,
    pub done_at: DateTime<Utc>,
    pub prev_due: Option<NaiveDate>,
    pub next_due: Option<NaiveDate>,
    pub deleted: bool,
    #[ts(type = "number")]
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, TS)]
#[ts(export, export_to = GEN)]
pub struct Section {
    pub id: Uuid,
    pub name: String,
    pub pos: f64,
    pub deleted: bool,
    #[ts(type = "number")]
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, TS)]
#[ts(export, export_to = GEN)]
pub struct Store {
    pub id: Uuid,
    pub name: String,
    pub pos: f64,
    pub section_order: Vec<Uuid>,
    pub hidden_sections: Vec<Uuid>,
    pub deleted: bool,
    #[ts(type = "number")]
    pub seq: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = GEN)]
pub enum ItemState {
    Need,
    Have,
}

impl ItemState {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemState::Need => "need",
            ItemState::Have => "have",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, TS)]
#[ts(export, export_to = GEN)]
pub struct Item {
    pub id: Uuid,
    pub name: String,
    pub section_id: Option<Uuid>,
    /// "need" or "have"
    #[ts(as = "ItemState")]
    pub state: String,
    pub note: String,
    pub state_changed_at: DateTime<Utc>,
    /// Set when ticked off while shopping; shows the item under "In cart".
    pub bought_at: Option<DateTime<Utc>>,
    /// A staple kept at home; only these show in the Pantry.
    pub pantry: bool,
    pub merged_into: Option<Uuid>,
    pub deleted: bool,
    #[ts(type = "number")]
    pub seq: i64,
}

/// Every write a client makes. Ops are semantic, so the server can resolve
/// concurrent offline edits sensibly instead of diffing rows.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "data")]
#[ts(export, export_to = GEN)]
pub enum OpKind {
    #[serde(rename = "task.upsert")]
    TaskUpsert {
        id: Uuid,
        title: String,
        note: String,
        repeat: Option<Repeat>,
        due_date: Option<NaiveDate>,
    },
    #[serde(rename = "task.delete")]
    TaskDelete { id: Uuid },
    /// `due` is the occurrence being completed, so two phones completing the
    /// same occurrence offline count once.
    #[serde(rename = "task.complete")]
    TaskComplete {
        id: Uuid,
        completion_id: Uuid,
        due: Option<NaiveDate>,
        done_on: NaiveDate,
    },
    #[serde(rename = "task.uncomplete")]
    TaskUncomplete { completion_id: Uuid },
    #[serde(rename = "item.upsert")]
    ItemUpsert {
        id: Uuid,
        name: String,
        section_id: Option<Uuid>,
        /// Only used when creating.
        state: Option<ItemState>,
    },
    /// `shopping` is true when ticked off on the Shopping screen, which puts
    /// the item in the shared cart.
    #[serde(rename = "item.set_state")]
    ItemSetState {
        id: Uuid,
        state: ItemState,
        #[serde(default)]
        shopping: bool,
    },
    #[serde(rename = "item.set_pantry")]
    ItemSetPantry { id: Uuid, pantry: bool },
    /// "Done shopping": empties the cart on every phone.
    #[serde(rename = "cart.clear")]
    CartClear {},
    #[serde(rename = "item.set_note")]
    ItemSetNote { id: Uuid, note: String },
    #[serde(rename = "item.delete")]
    ItemDelete { id: Uuid },
    #[serde(rename = "section.upsert")]
    SectionUpsert { id: Uuid, name: String, pos: f64 },
    #[serde(rename = "section.delete")]
    SectionDelete { id: Uuid },
    #[serde(rename = "store.upsert")]
    StoreUpsert {
        id: Uuid,
        name: String,
        pos: f64,
        section_order: Vec<Uuid>,
        #[serde(default)]
        hidden_sections: Vec<Uuid>,
    },
    #[serde(rename = "store.delete")]
    StoreDelete { id: Uuid },
    #[serde(rename = "member.rename")]
    MemberRename { id: Uuid, name: String },
}

impl OpKind {
    pub fn name(&self) -> &'static str {
        match self {
            OpKind::TaskUpsert { .. } => "task.upsert",
            OpKind::TaskDelete { .. } => "task.delete",
            OpKind::TaskComplete { .. } => "task.complete",
            OpKind::TaskUncomplete { .. } => "task.uncomplete",
            OpKind::ItemUpsert { .. } => "item.upsert",
            OpKind::ItemSetState { .. } => "item.set_state",
            OpKind::CartClear {} => "cart.clear",
            OpKind::ItemSetPantry { .. } => "item.set_pantry",
            OpKind::ItemSetNote { .. } => "item.set_note",
            OpKind::ItemDelete { .. } => "item.delete",
            OpKind::SectionUpsert { .. } => "section.upsert",
            OpKind::SectionDelete { .. } => "section.delete",
            OpKind::StoreUpsert { .. } => "store.upsert",
            OpKind::StoreDelete { .. } => "store.delete",
            OpKind::MemberRename { .. } => "member.rename",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct Op {
    pub op_id: Uuid,
    pub client_ts: DateTime<Utc>,
    #[serde(flatten)]
    pub kind: OpKind,
}

#[derive(Debug, Default, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct Changes {
    pub members: Vec<Member>,
    pub tasks: Vec<Task>,
    pub completions: Vec<Completion>,
    pub sections: Vec<Section>,
    pub stores: Vec<Store>,
    pub items: Vec<Item>,
}

#[derive(Debug, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct SyncResponse {
    #[ts(type = "number")]
    pub cursor: i64,
    /// True when `changes` is a full snapshot that replaces local state.
    pub full: bool,
    pub changes: Changes,
}

#[derive(Debug, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct OpsRequest {
    #[ts(type = "number")]
    pub since: i64,
    pub ops: Vec<Op>,
}

#[derive(Debug, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct OpResult {
    pub op_id: Uuid,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, TS)]
#[ts(export, export_to = GEN)]
pub struct OpsResponse {
    pub results: Vec<OpResult>,
    pub sync: SyncResponse,
}
