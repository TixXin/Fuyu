use fuyu_api::UserAct;

#[derive(Debug)]
pub enum Event {
    Act(UserAct),
    Press { act: UserAct, seal: String },
    Rows { list: String, from: u32, to: u32 },
    Drive { channel: String, value: f64, final_value: bool },
    Link(String),
}
