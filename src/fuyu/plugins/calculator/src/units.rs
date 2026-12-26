use std::f64::consts::PI;

use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

use crate::model::Tab;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnitCategory {
    Length,
    Area,
    Volume,
    Weight,
    Temperature,
    Speed,
    Time,
    Data,
    Angle,
    Pressure,
    Energy,
    Power,
}

pub const UNIT_CATEGORIES: [UnitCategory; 12] = [
    UnitCategory::Length,
    UnitCategory::Area,
    UnitCategory::Volume,
    UnitCategory::Weight,
    UnitCategory::Temperature,
    UnitCategory::Speed,
    UnitCategory::Time,
    UnitCategory::Data,
    UnitCategory::Angle,
    UnitCategory::Pressure,
    UnitCategory::Energy,
    UnitCategory::Power,
];

#[derive(Clone, Copy, Debug)]
enum Scale {
    Linear(f64),
    Celsius,
    Fahrenheit,
    Kelvin,
    Rankine,
    Reaumur,
}

#[derive(Clone, Copy, Debug)]
pub struct UnitDef {
    pub id: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
    scale: Scale,
}

const fn lin(id: &'static str, factor: f64, zh: &'static str, en: &'static str) -> UnitDef {
    UnitDef { id, zh, en, scale: Scale::Linear(factor) }
}

const LENGTH: &[UnitDef] = &[
    lin("km", 1000.0, "千米", "Kilometre"),
    lin("m", 1.0, "米", "Metre"),
    lin("dm", 0.1, "分米", "Decimetre"),
    lin("cm", 0.01, "厘米", "Centimetre"),
    lin("mm", 0.001, "毫米", "Millimetre"),
    lin("um", 1e-6, "微米", "Micrometre"),
    lin("nm", 1e-9, "纳米", "Nanometre"),
    lin("li", 500.0, "里", "Li (500 m)"),
    lin("zhang", 10.0 / 3.0, "丈", "Zhang"),
    lin("chi", 1.0 / 3.0, "尺", "Chi"),
    lin("cun", 1.0 / 30.0, "寸", "Cun"),
    lin("mi", 1609.344, "英里", "Mile"),
    lin("yd", 0.9144, "码", "Yard"),
    lin("ft", 0.3048, "英尺", "Foot"),
    lin("in", 0.0254, "英寸", "Inch"),
    lin("nmi", 1852.0, "海里", "Nautical mile"),
];

const AREA: &[UnitDef] = &[
    lin("km2", 1e6, "平方千米", "Square kilometre"),
    lin("ha", 1e4, "公顷", "Hectare"),
    lin("m2", 1.0, "平方米", "Square metre"),
    lin("dm2", 0.01, "平方分米", "Square decimetre"),
    lin("cm2", 1e-4, "平方厘米", "Square centimetre"),
    lin("mm2", 1e-6, "平方毫米", "Square millimetre"),
    lin("qing", 200_000.0 / 3.0, "顷", "Qing"),
    lin("mu", 2000.0 / 3.0, "亩", "Mu"),
    lin("acre", 4_046.856_422_4, "英亩", "Acre"),
    lin("mi2", 2_589_988.110_336, "平方英里", "Square mile"),
    lin("yd2", 0.836_127_36, "平方码", "Square yard"),
    lin("ft2", 0.092_903_04, "平方英尺", "Square foot"),
    lin("in2", 0.000_645_16, "平方英寸", "Square inch"),
];

const VOLUME: &[UnitDef] = &[
    lin("m3", 1000.0, "立方米", "Cubic metre"),
    lin("l", 1.0, "升", "Litre"),
    lin("dl", 0.1, "分升", "Decilitre"),
    lin("cl", 0.01, "厘升", "Centilitre"),
    lin("ml", 0.001, "毫升", "Millilitre"),
    lin("cm3", 0.001, "立方厘米", "Cubic centimetre"),
    lin("galUs", 3.785_411_784, "美制加仑", "US gallon"),
    lin("galUk", 4.546_09, "英制加仑", "UK gallon"),
    lin("qtUs", 0.946_352_946, "美制夸脱", "US quart"),
    lin("ptUs", 0.473_176_473, "美制品脱", "US pint"),
    lin("cupUs", 0.236_588_236_5, "美制杯", "US cup"),
    lin("flozUs", 0.029_573_529_562_5, "美制液量盎司", "US fluid ounce"),
    lin("tbsp", 0.014_786_764_781_25, "汤匙", "Tablespoon"),
    lin("tsp", 0.004_928_921_593_75, "茶匙", "Teaspoon"),
    lin("ft3", 28.316_846_592, "立方英尺", "Cubic foot"),
    lin("in3", 0.016_387_064, "立方英寸", "Cubic inch"),
];

const WEIGHT: &[UnitDef] = &[
    lin("t", 1e6, "吨", "Tonne"),
    lin("kg", 1000.0, "千克", "Kilogram"),
    lin("g", 1.0, "克", "Gram"),
    lin("mg", 0.001, "毫克", "Milligram"),
    lin("ug", 1e-6, "微克", "Microgram"),
    lin("jin", 500.0, "斤", "Jin"),
    lin("liang", 50.0, "两", "Liang"),
    lin("qian", 5.0, "钱", "Qian"),
    lin("lb", 453.592_37, "磅", "Pound"),
    lin("oz", 28.349_523_125, "盎司", "Ounce"),
    lin("st", 6_350.293_18, "英石", "Stone"),
    lin("ct", 0.2, "克拉", "Carat"),
    lin("tonUs", 907_184.74, "美吨", "US ton"),
    lin("tonUk", 1_016_046.908_8, "英吨", "UK ton"),
];

const TEMPERATURE: &[UnitDef] = &[
    UnitDef { id: "c", zh: "摄氏度 °C", en: "Celsius °C", scale: Scale::Celsius },
    UnitDef { id: "f", zh: "华氏度 °F", en: "Fahrenheit °F", scale: Scale::Fahrenheit },
    UnitDef { id: "k", zh: "开尔文 K", en: "Kelvin K", scale: Scale::Kelvin },
    UnitDef { id: "r", zh: "兰氏度 °R", en: "Rankine °R", scale: Scale::Rankine },
    UnitDef { id: "re", zh: "列氏度 °Ré", en: "Réaumur °Ré", scale: Scale::Reaumur },
];

const SPEED: &[UnitDef] = &[
    lin("mps", 1.0, "米 / 秒", "Metres per second"),
    lin("kmh", 1.0 / 3.6, "千米 / 时", "Kilometres per hour"),
    lin("mph", 0.447_04, "英里 / 时", "Miles per hour"),
    lin("kn", 1852.0 / 3600.0, "节", "Knot"),
    lin("fps", 0.3048, "英尺 / 秒", "Feet per second"),
    lin("mach", 340.3, "马赫", "Mach"),
    lin("c", 299_792_458.0, "光速", "Speed of light"),
];

const TIME: &[UnitDef] = &[
    lin("ns", 1e-9, "纳秒", "Nanosecond"),
    lin("us", 1e-6, "微秒", "Microsecond"),
    lin("ms", 0.001, "毫秒", "Millisecond"),
    lin("s", 1.0, "秒", "Second"),
    lin("min", 60.0, "分钟", "Minute"),
    lin("h", 3600.0, "小时", "Hour"),
    lin("d", 86400.0, "天", "Day"),
    lin("wk", 604_800.0, "周", "Week"),
    lin("mo", 2_629_746.0, "月（平均）", "Month (average)"),
    lin("yr", 31_556_952.0, "年（平均）", "Year (average)"),
    lin("dec", 315_569_520.0, "十年", "Decade"),
    lin("cen", 3_155_695_200.0, "世纪", "Century"),
];

const DATA: &[UnitDef] = &[
    lin("bit", 0.125, "比特 bit", "Bit"),
    lin("B", 1.0, "字节 B", "Byte B"),
    lin("KB", 1e3, "KB（1000）", "KB (1000)"),
    lin("MB", 1e6, "MB（1000²）", "MB (1000²)"),
    lin("GB", 1e9, "GB（1000³）", "GB (1000³)"),
    lin("TB", 1e12, "TB（1000⁴）", "TB (1000⁴)"),
    lin("PB", 1e15, "PB（1000⁵）", "PB (1000⁵)"),
    lin("KiB", 1024.0, "KiB（1024）", "KiB (1024)"),
    lin("MiB", 1_048_576.0, "MiB（1024²）", "MiB (1024²)"),
    lin("GiB", 1_073_741_824.0, "GiB（1024³）", "GiB (1024³)"),
    lin("TiB", 1_099_511_627_776.0, "TiB（1024⁴）", "TiB (1024⁴)"),
    lin("PiB", 1_125_899_906_842_624.0, "PiB（1024⁵）", "PiB (1024⁵)"),
];

const ANGLE: &[UnitDef] = &[
    lin("deg", 1.0, "度 °", "Degree °"),
    lin("rad", 180.0 / PI, "弧度", "Radian"),
    lin("grad", 0.9, "百分度", "Gradian"),
    lin("arcmin", 1.0 / 60.0, "角分 ′", "Arcminute ′"),
    lin("arcsec", 1.0 / 3600.0, "角秒 ″", "Arcsecond ″"),
    lin("turn", 360.0, "圈", "Turn"),
];

const PRESSURE: &[UnitDef] = &[
    lin("Pa", 1.0, "帕 Pa", "Pascal Pa"),
    lin("kPa", 1e3, "千帕 kPa", "Kilopascal kPa"),
    lin("MPa", 1e6, "兆帕 MPa", "Megapascal MPa"),
    lin("hPa", 100.0, "百帕 hPa", "Hectopascal hPa"),
    lin("bar", 1e5, "巴 bar", "Bar"),
    lin("atm", 101_325.0, "标准大气压 atm", "Atmosphere atm"),
    lin("psi", 6_894.757_293_168, "磅力 / 平方英寸 psi", "PSI"),
    lin("mmHg", 133.322_387_415, "毫米汞柱 mmHg", "mmHg"),
    lin("kgfcm2", 98_066.5, "公斤力 / 平方厘米", "kgf/cm²"),
];

const ENERGY: &[UnitDef] = &[
    lin("J", 1.0, "焦耳 J", "Joule J"),
    lin("kJ", 1e3, "千焦 kJ", "Kilojoule kJ"),
    lin("MJ", 1e6, "兆焦 MJ", "Megajoule MJ"),
    lin("cal", 4.184, "卡 cal", "Calorie cal"),
    lin("kcal", 4184.0, "千卡（大卡）", "Kilocalorie kcal"),
    lin("Wh", 3600.0, "瓦时 Wh", "Watt-hour Wh"),
    lin("kWh", 3.6e6, "千瓦时（度）", "Kilowatt-hour kWh"),
    lin("eV", 1.602_176_634e-19, "电子伏特 eV", "Electronvolt eV"),
    lin("BTU", 1_055.055_852_62, "英热单位 BTU", "BTU"),
];

const POWER: &[UnitDef] = &[
    lin("W", 1.0, "瓦 W", "Watt W"),
    lin("kW", 1e3, "千瓦 kW", "Kilowatt kW"),
    lin("MW", 1e6, "兆瓦 MW", "Megawatt MW"),
    lin("hp", 745.699_871_582_27, "英制马力 hp", "Horsepower hp"),
    lin("ps", 735.498_75, "公制马力 PS", "Metric horsepower PS"),
    lin("kcalh", 4184.0 / 3600.0, "千卡 / 时", "kcal per hour"),
    lin("BTUh", 1_055.055_852_62 / 3600.0, "BTU / 时", "BTU per hour"),
];

impl UnitCategory {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Area => "area",
            Self::Volume => "volume",
            Self::Weight => "weight",
            Self::Temperature => "temperature",
            Self::Speed => "speed",
            Self::Time => "time",
            Self::Data => "data",
            Self::Angle => "angle",
            Self::Pressure => "pressure",
            Self::Energy => "energy",
            Self::Power => "power",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        UNIT_CATEGORIES.into_iter().find(|cat| cat.id() == id)
    }

    pub const fn from_tab(tab: Tab) -> Option<Self> {
        match tab {
            Tab::Length => Some(Self::Length),
            Tab::Area => Some(Self::Area),
            Tab::Volume => Some(Self::Volume),
            Tab::Weight => Some(Self::Weight),
            Tab::Temperature => Some(Self::Temperature),
            Tab::Speed => Some(Self::Speed),
            Tab::Time => Some(Self::Time),
            Tab::Data => Some(Self::Data),
            Tab::Angle => Some(Self::Angle),
            Tab::Pressure => Some(Self::Pressure),
            Tab::Energy => Some(Self::Energy),
            Tab::Power => Some(Self::Power),
            _ => None,
        }
    }

    pub const fn default_unit(self) -> &'static str {
        match self {
            Self::Length => "m",
            Self::Area => "m2",
            Self::Volume => "l",
            Self::Weight => "kg",
            Self::Temperature => "c",
            Self::Speed => "kmh",
            Self::Time => "h",
            Self::Data => "GB",
            Self::Angle => "deg",
            Self::Pressure => "kPa",
            Self::Energy => "kcal",
            Self::Power => "kW",
        }
    }

    pub const fn units(self) -> &'static [UnitDef] {
        match self {
            Self::Length => LENGTH,
            Self::Area => AREA,
            Self::Volume => VOLUME,
            Self::Weight => WEIGHT,
            Self::Temperature => TEMPERATURE,
            Self::Speed => SPEED,
            Self::Time => TIME,
            Self::Data => DATA,
            Self::Angle => ANGLE,
            Self::Pressure => PRESSURE,
            Self::Energy => ENERGY,
            Self::Power => POWER,
        }
    }
}

impl UnitDef {
    fn to_base(self, value: f64) -> f64 {
        match self.scale {
            Scale::Linear(factor) => value * factor,
            Scale::Celsius => value,
            Scale::Fahrenheit => (value - 32.0) * 5.0 / 9.0,
            Scale::Kelvin => value - 273.15,
            Scale::Rankine => (value - 491.67) * 5.0 / 9.0,
            Scale::Reaumur => value * 1.25,
        }
    }

    fn of_base(self, value: f64) -> f64 {
        match self.scale {
            Scale::Linear(factor) => value / factor,
            Scale::Celsius => value,
            Scale::Fahrenheit => value * 9.0 / 5.0 + 32.0,
            Scale::Kelvin => value + 273.15,
            Scale::Rankine => (value + 273.15) * 9.0 / 5.0,
            Scale::Reaumur => value * 0.8,
        }
    }
}

pub fn find_unit(category: UnitCategory, id: &str) -> Option<UnitDef> {
    category.units().iter().copied().find(|unit| unit.id == id)
}

pub fn unit_label(category: UnitCategory, id: &str, env: &Env) -> String {
    let key = format!("units.{}_{id}", category.id());
    env.t(&key).to_owned()
}

pub fn convert_unit(category: UnitCategory, value: f64, from: &str, to: &str) -> Option<f64> {
    let source = find_unit(category, from)?;
    let target = find_unit(category, to)?;
    if from == to {
        return Some(value);
    }
    Some(target.of_base(source.to_base(value)))
}

pub fn convert_all(category: UnitCategory, value: f64, from: &str) -> Vec<(&'static str, f64)> {
    let Some(source) = find_unit(category, from) else {
        return Vec::new();
    };
    let base = source.to_base(value);
    category
        .units()
        .iter()
        .filter(|unit| unit.id != from)
        .map(|unit| (unit.id, unit.of_base(base)))
        .collect()
}
