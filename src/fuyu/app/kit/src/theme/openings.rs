use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub time: Duration,
    pub delay: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    pub width: Span,
    pub height: Span,
    pub radius: Span,
    pub enter: Span,
    pub leave: Duration,
    pub bloom: Duration,
    pub rebound: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub open: Opening,
    pub close: Opening,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calm {
    pub open: Duration,
    pub close: Duration,
    pub enter: Duration,
    pub leave: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Openings {
    pub unified: Pair,
    pub pop: Pair,
    pub lively: Pair,
    pub spring: Pair,
    pub snappy: Pair,
    pub soft: Pair,
    pub unfold: Pair,
    pub smooth: Pair,
    pub fast: Pair,
    pub bouncy: Pair,
    pub still: Pair,
    pub slide: Duration,
    pub calm: Calm,
}

const fn span((time, delay): (u64, u64)) -> Span {
    Span { time: Duration::from_millis(time), delay: Duration::from_millis(delay) }
}

const fn opening([width, height, radius, enter]: [(u64, u64); 4], leave: u64, bloom: u64) -> Opening {
    Opening {
        width: span(width),
        height: span(height),
        radius: span(radius),
        enter: span(enter),
        leave: Duration::from_millis(leave),
        bloom: Duration::from_millis(bloom),
        rebound: Duration::ZERO,
    }
}

const STILL: Opening = opening([(0, 0); 4], 0, 0);

impl Openings {
    pub const STANDARD: Self = Self {
        unified: Pair {
            open: opening([(560, 0), (560, 0), (560, 0), (300, 0)], 60, 360),
            close: opening([(400, 0), (400, 0), (400, 0), (100, 200)], 100, 300),
        },
        pop: Pair {
            open: opening([(680, 0), (530, 30), (530, 0), (220, 20)], 60, 360),
            close: Opening { rebound: Duration::from_millis(60), ..opening([(400, 0), (400, 18), (400, 0), (60, 200)], 60, 300) },
        },
        lively: Pair {
            open: opening([(450, 0), (480, 30), (450, 0), (110, 0)], 80, 360),
            close: opening([(300, 0), (280, 0), (280, 0), (120, 160)], 120, 280),
        },
        spring: Pair {
            open: opening([(550, 0), (500, 0), (450, 0), (250, 120)], 120, 440),
            close: opening([(550, 0), (500, 0), (450, 0), (250, 220)], 250, 360),
        },
        snappy: Pair {
            open: opening([(340, 0), (380, 0), (340, 0), (180, 60)], 100, 300),
            close: opening([(240, 0), (260, 0), (240, 0), (100, 140)], 100, 220),
        },
        soft: Pair {
            open: opening([(480, 0), (480, 0), (480, 0), (200, 140)], 100, 400),
            close: opening([(340, 0), (340, 0), (340, 0), (140, 180)], 140, 300),
        },
        unfold: Pair {
            open: opening([(300, 0), (380, 90), (380, 0), (200, 170)], 90, 400),
            close: opening([(260, 120), (240, 0), (260, 0), (140, 300)], 140, 300),
        },
        smooth: Pair {
            open: opening([(560, 0), (560, 0), (560, 0), (260, 160)], 120, 440),
            close: opening([(400, 0), (380, 0), (340, 0), (120, 100)], 120, 360),
        },
        fast: Pair {
            open: opening([(280, 0), (260, 0), (240, 0), (160, 40)], 100, 240),
            close: opening([(200, 0), (200, 0), (180, 0), (100, 50)], 100, 200),
        },
        bouncy: Pair {
            open: opening([(680, 0), (560, 0), (578, 0), (250, 160)], 120, 440),
            close: opening([(600, 0), (540, 0), (510, 0), (200, 287)], 200, 360),
        },
        still: Pair { open: STILL, close: STILL },
        slide: Duration::from_millis(320),
        calm: Calm {
            open: Duration::from_millis(240),
            close: Duration::from_millis(160),
            enter: Duration::from_millis(160),
            leave: Duration::from_millis(120),
        },
    };
}
