use super::paint::{Cut, Picture};

const CONTRAST: u32 = 40;
const LARGEST: u32 = 160;

fn luma(pixel: &[u8; 4]) -> u32 {
    (54 * u32::from(pixel[0]) + 183 * u32::from(pixel[1]) + 19 * u32::from(pixel[2])) / 256
}

pub fn letter_height(picture: &Picture, area: Cut) -> u32 {
    let Some(area) = area.overlap(picture.whole()) else { return 0 };
    let (mut tallest, mut run) = (0, 0);
    for y in 0..area.height {
        let from = ((area.y as u32 + y) * picture.width() + area.x as u32) as usize * 4;
        let row = &picture.pixels[from..from + area.width as usize * 4];
        let (low, high) = row.as_chunks::<4>().0.iter().map(luma).fold((u32::MAX, 0), |(low, high), value| (low.min(value), high.max(value)));
        run = if high - low.min(high) > CONTRAST { run + 1 } else { 0 };
        tallest = tallest.max(run);
    }
    tallest
}

fn covering(picture: &Picture, area: Cut, least: u32) -> u32 {
    let follows = letter_height(picture, area).div_ceil(2);
    follows.min(LARGEST).max(least)
}

pub fn cell_size(picture: &Picture, area: Cut, width: f32) -> u32 {
    covering(picture, area, ((width * 3.0).round() as u32).max(6))
}

pub fn blur_step(picture: &Picture, area: Cut, width: f32) -> u32 {
    covering(picture, area, ((width * 2.0).round() as u32).max(4))
}

fn edges(start: i32, length: u32, cell: u32) -> Vec<i32> {
    let end = start + length as i32;
    let cell = cell.max(1) as i32;
    let mut edges = vec![start];
    let mut at = start;
    while at < end {
        let next = at + cell;
        at = if end - next < cell / 2 { end } else { next };
        edges.push(at);
    }
    edges
}

fn average(picture: &Picture, block: Cut) -> [u8; 4] {
    let Some(block) = block.overlap(picture.whole()) else { return [0; 4] };
    let mut sum = [0u64; 4];
    for y in 0..block.height {
        let from = ((block.y as u32 + y) * picture.width() + block.x as u32) as usize * 4;
        for pixel in picture.pixels[from..from + block.width as usize * 4].as_chunks::<4>().0 {
            for (channel, sum) in sum.iter_mut().enumerate() {
                *sum += u64::from(pixel[channel]);
            }
        }
    }
    let count = u64::from(block.width) * u64::from(block.height);
    sum.map(|sum| ((sum + count / 2) / count) as u8)
}

fn put(layer: &mut [u8], region: Cut, x: i32, y: i32, color: [u8; 4]) {
    let to = ((y - region.y) as u32 * region.width + (x - region.x) as u32) as usize * 4;
    layer[to..to + 4].copy_from_slice(&color);
}

pub fn mosaic(layer: &mut [u8], region: Cut, picture: &Picture, limit: Cut, cell: u32) {
    let across = edges(limit.x, limit.width, cell);
    for rows in edges(limit.y, limit.height, cell).windows(2) {
        if rows[1] <= region.y || rows[0] >= region.y + region.height as i32 {
            continue;
        }
        for columns in across.windows(2) {
            let block = Cut { x: columns[0], y: rows[0], width: (columns[1] - columns[0]) as u32, height: (rows[1] - rows[0]) as u32 };
            let Some(shown) = block.overlap(region) else { continue };
            let color = average(picture, block);
            for y in shown.y..shown.y + shown.height as i32 {
                for x in shown.x..shown.x + shown.width as i32 {
                    put(layer, region, x, y, color);
                }
            }
        }
    }
}

pub fn blur(layer: &mut [u8], region: Cut, picture: &Picture, limit: Cut, step: u32) {
    let Some(shown) = limit.overlap(region) else { return };
    let step = step.max(2) as i32;
    let across = limit.width as i32 / step + 5;
    let down = limit.height as i32 / step + 5;
    let (left, top) = (limit.x - step * 2, limit.y - step * 2);
    let first = ((shown.y - top) / step - 1).max(0);
    let end = ((shown.y + shown.height as i32 - top) / step + 2).min(down);
    let mut small = Vec::with_capacity((across * (end - first)) as usize);
    for row in first..end {
        for column in 0..across {
            let x = (left + column * step).clamp(0, picture.width() as i32 - 1);
            let y = (top + row * step).clamp(0, picture.height() as i32 - 1);
            small.push(average(picture, Cut { x, y, width: step as u32, height: step as u32 }));
        }
    }
    for y in shown.y..shown.y + shown.height as i32 {
        let fy = ((y - top) as f32 + 0.5) / step as f32 - 0.5;
        for x in shown.x..shown.x + shown.width as i32 {
            let fx = ((x - left) as f32 + 0.5) / step as f32 - 0.5;
            let (column, row) = ((fx as i32).clamp(0, across - 2), (fy as i32).clamp(0, down - 2));
            let (tx, ty) = ((fx - column as f32).clamp(0.0, 1.0), (fy - row as f32).clamp(0.0, 1.0));
            let at = |column: i32, row: i32| small[((row - first) * across + column) as usize];
            let (a, b, c, d) = (at(column, row), at(column + 1, row), at(column, row + 1), at(column + 1, row + 1));
            let color = std::array::from_fn(|channel| {
                let upper = f32::from(a[channel]) * (1.0 - tx) + f32::from(b[channel]) * tx;
                let lower = f32::from(c[channel]) * (1.0 - tx) + f32::from(d[channel]) * tx;
                (upper * (1.0 - ty) + lower * ty).round() as u8
            });
            put(layer, region, x, y, color);
        }
    }
}
