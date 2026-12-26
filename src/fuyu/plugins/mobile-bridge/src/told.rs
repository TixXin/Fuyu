use fuyu_contracts_agents::approvals::Approval;
use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::Bytes;
use fuyu_system_relay::{Phone, Shown};

use crate::services::{Relay, RelayV1};
use crate::state::Numbered;
use crate::wire::unb64;
use crate::{Act, MobileBridge};

const MAX_NUMBERS: usize = 1000;

#[derive(Default)]
pub struct Told {
    phones: Option<Vec<Phone>>,
    telling: bool,
    failed: bool,
}

pub async fn numbered(relay: &dyn Relay, listed: Vec<Approval>) -> Vec<(u64, Approval)> {
    let mut all = Vec::new();
    for one in listed {
        let shown = Shown::new(one.id.clone(), one.digest.clone());
        if let Ok(number) = relay.number(Caller::default(), shown).await {
            all.push((number, one));
        }
    }
    all
}

impl MobileBridge {
    fn paired_phones(&self) -> Vec<Phone> {
        let phone = |device: &crate::book::Device| Some(Phone::new().with_public(Bytes(unb64(&device.public_key)?)).with_name(device.name.clone()));
        self.book.devices.iter().filter_map(phone).collect()
    }

    pub fn sync_phones(&mut self, cx: &mut Cx<Act>) {
        let told = &self.run.told;
        if told.telling || told.failed {
            return;
        }
        let phones = self.paired_phones();
        if told.phones.as_ref() == Some(&phones) {
            return;
        }
        self.run.told.telling = true;
        let relay = cx.service::<RelayV1>();
        cx.run(
            async move {
                let done = relay.phones(Caller::default(), phones.clone()).await;
                (phones, done)
            },
            |(phones, done)| Act::PhonesTold { phones, done },
        );
    }

    pub fn phones_told(&mut self, phones: Vec<Phone>, done: &Result<(), Failure>) {
        self.run.told = Told { phones: done.is_ok().then_some(phones), telling: false, failed: done.is_err() };
    }

    pub fn tell_phones_again(&mut self) {
        self.run.told.failed = false;
    }

    pub fn note_number(&mut self, number: u64, one: &Approval) {
        self.live.numbers.retain(|known| known.number != number && !(known.id == one.id && known.digest == one.digest));
        while self.live.numbers.len() >= MAX_NUMBERS {
            self.live.numbers.pop_front();
        }
        self.live.numbers.push_back(Numbered { number, id: one.id.clone(), digest: one.digest.clone() });
    }
}
