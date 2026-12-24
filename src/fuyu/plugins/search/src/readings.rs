use fuyu_system_data::text::Spelling;

const MOST: usize = 8;
const BETWEEN: char = '|';
const STAND_INS: &[(char, &str)] = &[
    ('行', "航"), ('乐', "月"), ('重', "虫"), ('长', "常"), ('调', "条"), ('还', "环"), ('都', "督"),
    ('会', "快"), ('传', "撰"), ('弹', "谈"), ('参', "深"), ('藏', "葬"), ('朝', "招"), ('单', "善"),
    ('率', "帅"), ('便', "骈"), ('角', "决"), ('觉', "叫"), ('降', "详"), ('校', "叫"), ('系', "寄"),
    ('盛', "成"), ('石', "蛋"), ('说', "税"), ('宿', "秀"), ('曾', "增"), ('薄', "博"), ('屏', "饼"),
    ('厦', "夏"), ('区', "欧"), ('模', "木"), ('奇', "机"), ('强', "将"), ('塞', "色"), ('省', "醒"),
    ('识', "志"), ('折', "蛇"), ('卡', "恰"), ('车', "居"), ('没', "莫"), ('畜', "序"), ('炮', "包"),
    ('露', "漏"), ('给', "几"), ('解', "谢"), ('仇', "求"), ('秘', "必"), ('的', "敌"),
    ('地', "德"), ('了', "料"), ('番', "潘"), ('泊', "博"), ('查', "扎"), ('剥', "包"), ('削', "消"),
    ('壳', "俏"), ('贾', "古"), ('什', "十"), ('陆', "六"),
];

pub fn others(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    for one in text.chars() {
        let stand_ins = STAND_INS.iter().find(|(known, _)| *known == one).map_or("", |(_, stand_ins)| stand_ins);
        let more = all.iter().flat_map(|begun| stand_ins.chars().map(move |stand_in| format!("{begun}{stand_in}")));
        let more: Vec<String> = more.take(MOST - all.len()).collect();
        all.iter_mut().for_each(|begun| begun.push(one));
        all.extend(more);
    }
    all.split_off(1)
}

pub fn together(all: &[Spelling]) -> Spelling {
    let mut kept: Vec<&Spelling> = Vec::new();
    for one in all {
        if !kept.contains(&one) {
            kept.push(one);
        }
    }
    let join = |part: fn(&Spelling) -> &str| {
        kept.iter().map(|one| part(one)).collect::<Vec<_>>().join(&BETWEEN.to_string())
    };
    Spelling { full: join(|one| &one.full), initials: join(|one| &one.initials) }
}

pub fn begins(all: &str, wanted: &str) -> bool {
    all.split(BETWEEN).any(|one| one.starts_with(wanted))
}
