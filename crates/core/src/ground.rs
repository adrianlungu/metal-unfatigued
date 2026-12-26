//! Paints the ground anew from a few large materials.
//!
//! A map of the game is a grid of squares, each showing one of about a thousand
//! small pictures, tiles of 32x32 texels. They still decide what is where, and
//! its colour. The surface comes from materials that run on across the squares,
//! so nothing repeats at their edges. One piece of [`SIDE`] x [`SIDE`] squares
//! is painted at a time, and fits its neighbours.
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::JpegDecoder;

/// Texels along a tile's side.
pub const TILE: usize = 32;
/// Squares along a piece's side.
pub const SIDE: usize = 8;
/// Texels around a piece that its own look depends on.
const MARGIN: usize = 32;
const PIECE: usize = SIDE * TILE;
const FIELD: usize = PIECE + 2 * MARGIN;

type Colour = [f32; 3];

/// A seamless square picture. 100 leaves a channel of the map's colour as it is.
struct Material {
    size: usize,
    rgb: Vec<u8>,
}

impl Material {
    fn at(&self, x: usize, y: usize) -> Colour {
        let at = (y % self.size * self.size + x % self.size) * 3;
        core::array::from_fn(|channel| f32::from(self.rgb[at + channel]) / 100.0)
    }
}

/// A plant seen from above, RGBA.
struct Plant {
    size: usize,
    rgba: Vec<u8>,
}

impl Plant {
    /// Between pixels, `x` and `y` from 0 to 1.
    fn at(&self, x: f32, y: f32) -> [f32; 4] {
        let last = (self.size - 1) as f32;
        let (x, y) = (x.clamp(0.0, 1.0) * last, y.clamp(0.0, 1.0) * last);
        let (left, top) = (x as usize, y as usize);
        let (right, bottom) = ((left + 1).min(self.size - 1), (top + 1).min(self.size - 1));
        let (u, v) = (x.fract(), y.fract());
        let pixel =
            |x: usize, y: usize, c: usize| f32::from(self.rgba[(y * self.size + x) * 4 + c]);
        core::array::from_fn(|c| {
            let above = pixel(left, top, c) * (1.0 - u) + pixel(right, top, c) * u;
            let below = pixel(left, bottom, c) * (1.0 - u) + pixel(right, bottom, c) * u;
            above * (1.0 - v) + below * v
        })
    }
}

pub struct Materials {
    /// Pixels per texel.
    pub detail: usize,
    soil: Material,
    clods: Material,
    rock: Material,
    scree: Material,
    plants: Vec<Plant>,
}

impl Materials {
    /// `"MUGROUND"`, then little-endian `u32`s: the detail, the number of
    /// materials, each one's length and JPEG, the number of plants, each one's
    /// size and RGBA.
    pub fn read(file: &[u8]) -> Option<Self> {
        let mut rest = file.strip_prefix(b"MUGROUND")?;
        fn number(rest: &mut &[u8]) -> Option<usize> {
            let (number, after) = rest.split_first_chunk()?;
            *rest = after;
            usize::try_from(u32::from_le_bytes(*number)).ok()
        }
        fn bytes<'a>(rest: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
            let (bytes, after) = rest.split_at_checked(length)?;
            *rest = after;
            Some(bytes)
        }
        let detail = number(&mut rest).filter(|detail| (1..=8).contains(detail))?;
        if number(&mut rest)? != 4 {
            return None;
        }
        let mut material = || {
            let length = number(&mut rest)?;
            let mut jpeg = JpegDecoder::new(ZCursor::new(bytes(&mut rest, length)?));
            let rgb = jpeg.decode().ok()?;
            let size = usize::from(jpeg.info()?.width);
            (size > 0 && rgb.len() == size * size * 3).then_some(Material { size, rgb })
        };
        let (soil, clods, rock, scree) = (material()?, material()?, material()?, material()?);
        let plants = (0..number(&mut rest)?)
            .map(|_| {
                let size = number(&mut rest).filter(|size| (1..=256).contains(size))?;
                let rgba = bytes(&mut rest, size * size * 4)?.to_vec();
                Some(Plant { size, rgba })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            detail,
            soil,
            clods,
            rock,
            scree,
            plants,
        })
    }

    /// Pixels along the side of a painted piece.
    pub fn piece(&self) -> usize {
        PIECE * self.detail
    }
}

/// One level of a map, as the game has it.
pub struct Map {
    pub width: usize,
    pub height: usize,
    /// The tile of each square, row by row.
    pub squares: Vec<u16>,
    /// The tiles' texels, one byte each.
    pub tiles: Vec<u8>,
    pub palette: Vec<[u8; 3]>,
}

impl Map {
    fn texel(&self, x: isize, y: isize) -> Colour {
        let inside =
            |at: isize, squares: usize| at.clamp(0, (squares * TILE) as isize - 1) as usize;
        let (x, y) = (inside(x, self.width), inside(y, self.height));
        let square = self.squares[y / TILE * self.width + x / TILE];
        let at = usize::from(square) * TILE * TILE + y % TILE * TILE + x % TILE;
        let index = self.tiles.get(at).copied().unwrap_or(0);
        self.palette[usize::from(index)].map(f32::from)
    }

    /// The colour of the plain ground: the most common one among the tiles, by
    /// how much of the map they cover.
    pub fn plain(&self) -> Colour {
        let mut uses = vec![0u32; self.tiles.len() / (TILE * TILE)];
        for &square in &self.squares {
            if let Some(uses) = uses.get_mut(usize::from(square)) {
                *uses += 1;
            }
        }
        // The game waits for this: a sample of the tiles and texels will do.
        let mut common: Vec<usize> = (0..uses.len()).filter(|&tile| uses[tile] > 0).collect();
        common.sort_by_key(|&tile| (core::cmp::Reverse(uses[tile]), tile));
        common.truncate(200);
        const SKIP: usize = 7;
        let means: Vec<(Colour, f32)> = common
            .into_iter()
            .map(|tile| {
                let uses = uses[tile];
                let texels = &self.tiles[tile * TILE * TILE..][..TILE * TILE];
                let mut sum = [0.0; 3];
                for &index in texels.iter().step_by(SKIP) {
                    let colour = self.palette[usize::from(index)];
                    for (sum, channel) in sum.iter_mut().zip(colour) {
                        *sum += f32::from(channel);
                    }
                }
                let count = (TILE * TILE).div_ceil(SKIP) as f32;
                (sum.map(|sum| sum / count), uses as f32)
            })
            .collect();
        // A single tile may fill the unused rim of a map.
        let most = means.iter().map(|(_, uses)| uses).sum::<f32>() / 20.0;
        let near = |a: &Colour, b: &Colour| distance(a, b) < 12.0;
        let weight = |of: &Colour| {
            let close = means.iter().filter(|(colour, _)| near(colour, of));
            close.map(|(_, uses)| uses.min(most)).sum::<f32>()
        };
        let Some(centre) = means
            .iter()
            .map(|(colour, _)| *colour)
            .max_by(|a, b| weight(a).total_cmp(&weight(b)))
        else {
            return [0.0; 3];
        };
        let mut sum = [0.0; 3];
        let mut total = 0.0;
        for (colour, uses) in means.iter().filter(|(colour, _)| near(colour, &centre)) {
            let uses = uses.min(most);
            total += uses;
            for (sum, channel) in sum.iter_mut().zip(colour) {
                *sum += channel * uses;
            }
        }
        sum.map(|sum| sum / total.max(1.0))
    }
}

/// Whether the materials are meant for a level with this plain ground. So far
/// that is the dry brown planet: elsewhere there are paved places, which must
/// not become rubble.
pub fn suits(plain: Colour) -> bool {
    distance(&plain, &[107.0, 89.0, 48.0]) < 14.0
}

/// The palettes in one of the game's `BGpalette.tbd` files. After the word
/// `DATA` and its length comes the data; before it, in `TBDF`, pairs of a type
/// and where in the data the thing is.
pub fn palettes(file: &[u8]) -> Vec<Vec<[u8; 3]>> {
    const PALETTE: [u8; 4] = 0x81ff_42aa_u32.to_le_bytes();
    let find = |name: &[u8]| file.windows(4).position(|bytes| bytes == name);
    let (Some(list), Some(data)) = (find(b"TBDF"), find(b"DATA")) else {
        return Vec::new();
    };
    let Some(entries) = file.get(list + 8..data) else {
        return Vec::new();
    };
    entries
        .chunks_exact(4)
        .zip(entries.chunks_exact(4).skip(1))
        .filter(|(kind, _)| **kind == PALETTE)
        .filter_map(|(_, at)| {
            let at = u32::from_le_bytes(at.try_into().ok()?) as usize;
            let colours = file.get(data + 8 + at + 8..)?.get(..256 * 4)?;
            Some(
                colours
                    .chunks_exact(4)
                    .map(|c| [c[0], c[1], c[2]])
                    .collect(),
            )
        })
        .collect()
}

/// About how the game's artists made colours grey: shares of red, green and
/// blue, and an offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grey([f32; 4]);

impl Grey {
    /// While a base is built before the battle, the game shows the map with
    /// `grey` for `colours`. None if that is not grey: some levels keep theirs.
    pub fn between(colours: &[[u8; 3]], grey: &[[u8; 3]]) -> Option<Self> {
        // The renderer leaves the first one out.
        let pairs = || colours.iter().zip(grey).skip(1);
        if pairs().any(|(_, [r, g, b])| r != g || g != b) {
            return None;
        }
        let terms = |&[r, g, b]: &[u8; 3]| [f64::from(r), f64::from(g), f64::from(b), 1.0];
        // Least squares: the normal equations, then elimination.
        let mut rows = [[0.0f64; 5]; 4];
        for (colour, grey) in pairs() {
            let terms = terms(colour);
            for (row, a) in rows.iter_mut().zip(terms) {
                for (sum, b) in row.iter_mut().zip(terms) {
                    *sum += a * b;
                }
                row[4] += a * f64::from(grey[0]);
            }
        }
        for i in 0..4 {
            // Keeps it solvable if the palette has no variety.
            rows[i][i] += 1e-3;
            let pivot = rows[i];
            for (j, row) in rows.iter_mut().enumerate() {
                if j != i {
                    let share = row[i] / pivot[i];
                    for (value, of_pivot) in row.iter_mut().zip(pivot) {
                        *value -= share * of_pivot;
                    }
                }
            }
        }
        Some(Self(core::array::from_fn(|i| {
            (rows[i][4] / rows[i][i]) as f32
        })))
    }

    /// The same picture as the game would show it in grey.
    pub fn of(&self, rgba: &[u8]) -> Vec<u8> {
        let [red, green, blue, offset] = self.0;
        let grey = |c: &[u8]| {
            let [r, g, b] = [c[0], c[1], c[2]].map(f32::from);
            let grey = (r * red + g * green + b * blue + offset).clamp(0.0, 255.0) as u8;
            [grey, grey, grey, c[3]]
        };
        rgba.chunks_exact(4).flat_map(grey).collect()
    }
}

fn distance(a: &Colour, b: &Colour) -> f32 {
    let [r, g, b] = core::array::from_fn(|i| a[i] - b[i]);
    (r * r + g * g + b * b * 1.5).sqrt()
}

/// 0 below `from`, 1 above `to`, smooth between.
fn step(x: f32, from: f32, to: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One value for each texel of a piece and its margin.
type Plane = Vec<f32>;

/// Gaussian blur.
fn blur(plane: &Plane, sigma: f32) -> Plane {
    let radius = (sigma * 2.6).ceil() as usize;
    let mut kernel: Vec<f32> = (0..=2 * radius)
        .map(|i| (-(i as f32 - radius as f32).powi(2) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|weight| *weight /= sum);
    along_both(plane, radius, |window| {
        window.iter().zip(&kernel).map(|(a, b)| a * b).sum()
    })
}

/// Replace every value by what `f` makes of its row, then of its column, up to
/// `radius` away.
fn along_both(plane: &Plane, radius: usize, f: impl Fn(&[f32]) -> f32) -> Plane {
    let turned = |plane: &Plane| {
        let mut out = vec![0.0; FIELD * FIELD];
        let mut line = vec![0.0; FIELD + 2 * radius];
        for (y, row) in plane.chunks_exact(FIELD).enumerate() {
            line[..radius].fill(row[0]);
            line[radius..radius + FIELD].copy_from_slice(row);
            line[radius + FIELD..].fill(row[FIELD - 1]);
            for (x, window) in line.windows(2 * radius + 1).enumerate() {
                out[x * FIELD + y] = f(window);
            }
        }
        out
    };
    turned(&turned(plane))
}

fn map2(a: &Plane, b: &Plane, f: impl Fn(f32, f32) -> f32) -> Plane {
    a.iter().zip(b).map(|(&a, &b)| f(a, b)).collect()
}

/// A number that depends on a place only.
fn chance(x: i32, y: i32, salt: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca77)
        ^ salt.wrapping_mul(0xc2b2_ae3d);
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    ((n ^ (n >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth hills and hollows between -1 and 1, `size` texels apart.
fn hills(x: f32, y: f32, size: f32, salt: u32) -> f32 {
    let (x, y) = (x / size, y / size);
    let (left, top) = (x.floor(), y.floor());
    let (u, v) = (step(x - left, 0.0, 1.0), step(y - top, 0.0, 1.0));
    let corner = |i: i32, j: i32| chance(left as i32 + i, top as i32 + j, salt);
    let above = corner(0, 0) * (1.0 - u) + corner(1, 0) * u;
    let below = corner(0, 1) * (1.0 - u) + corner(1, 1) * u;
    (above * (1.0 - v) + below * v) * 2.0 - 1.0
}

/// Places in a piece where the map shows a small plant: middle, in texels from
/// the field's corner, and how many texels it covers.
fn dots(green: &Plane) -> Vec<(f32, f32, usize)> {
    let mut left: Vec<bool> = green.iter().map(|&green| green > 0.0).collect();
    let mut found = Vec::new();
    for start in 0..left.len() {
        let mut open = vec![start];
        let (mut x, mut y, mut count, mut cut) = (0, 0, 0, false);
        while let Some(at) = open.pop() {
            if !std::mem::take(&mut left[at]) {
                continue;
            }
            let (column, row) = (at % FIELD, at / FIELD);
            (x, y, count) = (x + column, y + row, count + 1);
            if column == 0 || row == 0 || column == FIELD - 1 || row == FIELD - 1 {
                cut = true;
                continue;
            }
            open.extend([at - 1, at + 1, at - FIELD, at + FIELD]);
        }
        if count >= 4 && !cut {
            let mean = |sum: usize| sum as f32 / count as f32 + 0.5;
            found.push((mean(x), mean(y), count));
        }
    }
    found
}

/// What the map says about each texel of a piece.
struct Field {
    colour: [Plane; 3],
    rock: Plane,
    /// How broken the rock is.
    rough: Plane,
    /// Light and dark of small bumps.
    relief: Plane,
    dots: Vec<(f32, f32, usize)>,
}

fn field(map: &Map, plain: Colour, corner: [isize; 2]) -> Field {
    let texels: Vec<Colour> = (0..FIELD * FIELD)
        .map(|at| {
            let (x, y) = ((at % FIELD) as isize, (at / FIELD) as isize);
            let margin = MARGIN as isize;
            map.texel(corner[0] + x - margin, corner[1] + y - margin)
        })
        .collect();
    let channel = |c: usize| texels.iter().map(|texel| texel[c]).collect::<Plane>();
    let sharp = [channel(0), channel(1), channel(2)];
    // Greener than the plain ground.
    let green: Plane = texels
        .iter()
        .map(|[r, g, _]| (g - r) - (plain[1] - plain[0]) - 21.0)
        .collect();
    let some = |green: f32| if green > 0.0 { 1.0 } else { 0.0 };
    let plants = blur(&green.iter().map(|&green| some(green)).collect(), 4.0);
    let near = [0, 1, 2].map(|c| blur(&sharp[c], 2.5));
    let rock: Plane = (0..FIELD * FIELD)
        .map(|at| {
            let far = distance(&[near[0][at], near[1][at], near[2][at]], &plain);
            step(far, 14.0, 26.0) * (1.0 - step(plants[at], 0.05, 0.15))
        })
        .collect();
    // Close gaps where a slope happens to have the ground's colour, and drop
    // what is too small to be a rock.
    let closed = map2(&rock, &blur(&rock, 6.0), |rock, around| {
        rock.max(step(around, 0.4, 0.6))
    });
    let rock = map2(&closed, &blur(&closed, 5.0), |rock, around| {
        rock * step(around, 0.15, 0.25)
    });
    let light: Plane = texels.iter().map(|t| t.iter().sum::<f32>() / 3.0).collect();
    let busy = map2(&light, &blur(&light, 2.0), |a, b| (a - b).abs());
    Field {
        colour: [0, 1, 2].map(|c| blur(&sharp[c], 2.2)),
        rock: blur(&rock, 1.0),
        rough: blur(&busy, 4.0)
            .iter()
            .map(|&busy| step(busy, 7.0, 15.0))
            .collect(),
        relief: map2(&blur(&light, 1.2), &blur(&light, 9.0), |a, b| {
            ((a + 8.0) / (b + 8.0)).clamp(0.7, 1.3).powf(0.45)
        }),
        dots: dots(&green),
    }
}

/// Paint the piece in column `x` and row `y`, as RGBA from the top.
pub fn paint(map: &Map, plain: Colour, materials: &Materials, x: usize, y: usize) -> Vec<u8> {
    let corner = [x * PIECE, y * PIECE];
    let field = field(map, plain, corner.map(|at| at as isize));
    let (detail, side) = (materials.detail, materials.piece());
    let mut out: Vec<Colour> = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            // Where in the field, between texels, and where on the map.
            let place = |pixel: usize| (pixel as f32 + 0.5) / detail as f32 - 0.5 + MARGIN as f32;
            let (fx, fy) = (place(column), place(row));
            let (left, top) = (fx as usize, fy as usize);
            let (u, v) = (fx.fract(), fy.fract());
            let at = top * FIELD + left;
            let weights = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
            let get = |plane: &Plane| {
                plane[at] * weights[0]
                    + plane[at + 1] * weights[1]
                    + plane[at + FIELD] * weights[2]
                    + plane[at + FIELD + 1] * weights[3]
            };
            let (px, py) = (corner[0] * detail + column, corner[1] * detail + row);
            let (mx, my) = (px as f32 / detail as f32, py as f32 / detail as f32);
            let rock = get(&field.rock);
            let relief = get(&field.relief);
            let patches = hills(mx, my, 150.0, 1)
                + 0.6 * hills(mx, my, 43.0, 2)
                + 0.35 * hills(mx, my, 13.0, 3);
            let kind = step(patches, -0.5, 0.5);
            let (soil, clods) = (materials.soil.at(px, py), materials.clods.at(px, py));
            let tone = relief * (1.0 + 0.07 * hills(mx, my, 210.0, 4));
            let warm = 0.03 * hills(mx, my, 330.0, 5);
            let tint = [tone * (1.0 + warm), tone, tone * (1.0 - 2.0 * warm)];
            let mut colour: Colour = core::array::from_fn(|c| {
                plain[c] * (soil[c] * (1.0 - kind) + clods[c] * kind) * tint[c]
            });
            if rock > 0.0 {
                let rough = get(&field.rough);
                let (smooth, broken) = (materials.rock.at(px, py), materials.scree.at(px, py));
                let stone: Colour =
                    core::array::from_fn(|c| smooth[c] * (1.0 - rough) + broken[c] * rough);
                let grey = stone.iter().sum::<f32>() / 3.0;
                // Stones make the edge, not a blur, and stand on the soil.
                let ragged = 0.2 * hills(mx, my, 6.0, 6) + 0.12 * hills(mx, my, 2.5, 7);
                let edge = rock + 0.16 * (grey - 1.0) + ragged;
                let cover = step(edge, 0.36, 0.62);
                let foot = 1.0 - 0.35 * step(edge, 0.0, 0.45);
                for (c, channel) in colour.iter_mut().enumerate() {
                    let slope = get(&field.colour[c]) * (0.65 * grey + 0.35 * stone[c]) * 1.05;
                    *channel = *channel * foot * (1.0 - cover) + slope * cover;
                }
            }
            out.push(colour);
        }
    }
    for &(cx, cy, count) in &field.dots {
        grow(&mut out, materials, plain, corner, (cx, cy, count));
    }
    out.iter()
        .flat_map(|colour| {
            let [r, g, b] = colour.map(|channel| channel.clamp(0.0, 255.0) as u8);
            [r, g, b, 255]
        })
        .collect()
}

/// Put a plant, or a few for a large dot, where the map shows one.
fn grow(
    out: &mut [Colour],
    materials: &Materials,
    plain: Colour,
    corner: [usize; 2],
    (cx, cy, count): (f32, f32, usize),
) {
    if materials.plants.is_empty() {
        return;
    }
    let (detail, side) = (materials.detail as f32, materials.piece() as isize);
    let margin = MARGIN as f32;
    // The same place has the same plant, whichever piece it is painted for.
    let place = [
        corner[0] as f32 + cx - margin,
        corner[1] as f32 + cy - margin,
    ];
    let key = place.map(|at| (at * 4.0).round() as i32);
    for number in 0..1 + (count / 45).min(3) as u32 {
        let roll = |salt: u32| chance(key[0], key[1], 16 * number + salt);
        let plant = &materials.plants[(roll(1) * materials.plants.len() as f32) as usize];
        let spread = if count > 45 { 7.0 } else { 0.0 };
        let radius =
            1.05 * (count.min(45) as f32 / core::f32::consts::PI).sqrt() * (1.0 + 0.5 * roll(2));
        let radius = radius.clamp(2.0, 7.5) * detail;
        let x = (cx - margin + spread * (roll(3) - 0.5)) * detail;
        let y = (cy - margin + spread * (roll(4) - 0.5)) * detail;
        let (sin, cos) = (roll(5) * core::f32::consts::TAU).sin_cos();
        let bright = 0.85 + 0.3 * roll(6);
        // Green as the map's, on ground as bright as the map's.
        let light = (plain.iter().sum::<f32>() / 240.0).clamp(0.4, 1.4) * bright;
        let tint = [1.0 * light, 0.92 * light, 0.72 * light];
        let shade = radius * 0.2;
        let reach = radius * 1.5 + shade;
        let range = |middle: f32| {
            let from = ((middle - reach) as isize).clamp(0, side);
            from..((middle + reach) as isize + 1).clamp(0, side)
        };
        let alpha_at = |dx: f32, dy: f32| {
            let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
            let (u, v) = (u / (2.0 * radius) + 0.5, v / (2.0 * radius) + 0.5);
            if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                plant.at(u, v)
            } else {
                [0.0; 4]
            }
        };
        for row in range(y) {
            for column in range(x) {
                let (dx, dy) = (column as f32 - x, row as f32 - y);
                let shadow = alpha_at(dx - shade, dy - shade)[3] / 255.0;
                let [r, g, b, alpha] = alpha_at(dx, dy);
                let alpha = alpha / 255.0;
                let pixel = &mut out[(row * side + column) as usize];
                for (c, channel) in [r, g, b].into_iter().enumerate() {
                    let ground = pixel[c] * (1.0 - 0.5 * shadow);
                    pixel[c] = ground * (1.0 - alpha) + channel * tint[c] * alpha;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: [u8; 3] = [107, 88, 47];

    fn materials() -> Materials {
        let material = |size: usize| Material {
            size,
            rgb: (0..size * size * 3)
                .map(|n| 90 + (n * 7 % 21) as u8)
                .collect(),
        };
        Materials {
            detail: 2,
            soil: material(7),
            clods: material(5),
            rock: material(6),
            scree: material(9),
            plants: vec![Plant {
                size: 2,
                rgba: [60, 120, 60, 255].repeat(4),
            }],
        }
    }

    #[test]
    fn reads_the_materials_of_the_mod() {
        let file = include_bytes!("../../mod/ground.bin");
        let read = Materials::read(file).unwrap();
        assert_eq!((read.detail, read.plants.len()), (3, 24));
        for material in [&read.soil, &read.clods, &read.rock, &read.scree] {
            let mean = |c: usize| {
                let sum: usize = material
                    .rgb
                    .iter()
                    .skip(c)
                    .step_by(3)
                    .map(|&v| usize::from(v))
                    .sum();
                sum / (material.size * material.size)
            };
            // They leave the map's colours as they are, on the whole.
            assert!((0..3).all(|c| (94..=106).contains(&mean(c))));
        }
        assert!(Materials::read(&file[..file.len() / 2]).is_none());
    }

    /// Plain ground with a rock and a plant.
    fn map() -> Map {
        let mut tiles = vec![0; TILE * TILE];
        tiles.extend(vec![1; TILE * TILE]);
        let dot = |n: usize| (14..18).contains(&(n % TILE)) && (14..18).contains(&(n / TILE));
        tiles.extend((0..TILE * TILE).map(|n| if dot(n) { 2 } else { 0 }));
        let mut squares = vec![0; 24 * 16];
        for row in 4..7 {
            squares[row * 24 + 6..row * 24 + 11].fill(1);
        }
        squares[12 * 24 + 7] = 2;
        Map {
            width: 24,
            height: 16,
            squares,
            tiles,
            palette: vec![PLAIN, [190, 180, 170], [60, 130, 70]],
        }
    }

    fn pixel(piece: &[u8], side: usize, x: usize, y: usize) -> [i32; 3] {
        core::array::from_fn(|c| i32::from(piece[(y * side + x) * 4 + c]))
    }

    #[test]
    fn plain_ground_is_the_common_colour() {
        let plain = map().plain();
        assert_eq!(plain.map(|c| c.round() as u8), PLAIN);
        assert!(suits(plain));
        assert!(!suits([150.0, 150.0, 150.0]));
    }

    #[test]
    fn rock_and_plants_are_where_the_map_has_them() {
        let (map, materials) = (map(), materials());
        let side = materials.piece();
        let piece = paint(&map, map.plain(), &materials, 0, 0);
        assert_eq!(piece.len(), side * side * 4);
        let [r, _, b] = pixel(&piece, side, 7 * 64 + 32, 5 * 64 + 32);
        assert!(r > 140 && b > 120, "rock {r} {b}");
        let [r, _, b] = pixel(&piece, side, 64, 64);
        assert!(r < 140 && b < 70, "soil {r} {b}");
        let below = paint(&map, map.plain(), &materials, 0, 1);
        let [r, g, _] = pixel(&below, side, 7 * 64 + 32, 4 * 64 + 32);
        assert!(g > r, "plant {r} {g}");
    }

    #[test]
    fn neighbouring_pieces_fit() {
        let (map, materials) = (map(), materials());
        let side = materials.piece();
        let [left, right] = [0, 1].map(|x| paint(&map, map.plain(), &materials, x, 0));
        // The rock runs across the edge. The materials here vary by a fifth.
        for y in 0..side {
            let (a, b) = (pixel(&left, side, side - 1, y), pixel(&right, side, 0, y));
            for c in 0..3 {
                assert!((a[c] - b[c]).abs() < 60, "{y}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn learns_how_colours_became_grey() {
        let channel = |n: i32, c: u32| (chance(n, 0, c) * 200.0) as u8;
        let colours: Vec<_> = (0..256).map(|n| [0, 1, 2].map(|c| channel(n, c))).collect();
        let made = |[r, g, b]: [u8; 3]| {
            let sum = u32::from(r) * 4 + u32::from(g) * 5 + u32::from(b);
            [(sum / 10 + 20) as u8; 3]
        };
        let mut grey: Vec<_> = colours.iter().copied().map(made).collect();
        grey[0] = [0; 3];
        let how = Grey::between(&colours, &grey).unwrap();
        let [r, g, b] = colours[9];
        let shown = how.of(&[r, g, b, 255]);
        assert!(shown[0].abs_diff(grey[9][0]) <= 2);
        assert_eq!(shown[3], 255);
        assert_eq!(Grey::between(&colours, &colours), None);
    }

    #[test]
    fn reads_palettes_of_the_game() {
        let mut file = b"RIFF\0\0\0\0TBDF\x08\0\0\0".to_vec();
        file.extend(0x81ff_42aa_u32.to_le_bytes());
        file.extend(4u32.to_le_bytes());
        file.extend(b"DATA\0\0\0\0");
        file.extend([0; 4 + 8]);
        file.extend((0..256u32).flat_map(|n| [n as u8, 1, 2, 0]));
        let read = palettes(&file);
        assert_eq!(read.len(), 1);
        assert_eq!((read[0][0], read[0][255]), ([0, 1, 2], [255, 1, 2]));
        assert!(palettes(&file[..file.len() - 1]).is_empty());
    }

    #[test]
    fn broken_files_are_refused() {
        assert!(Materials::read(b"").is_none());
        assert!(Materials::read(b"MUGROUND\x03\0\0\0\x04\0\0\0\xff\0\0\0").is_none());
    }
}
