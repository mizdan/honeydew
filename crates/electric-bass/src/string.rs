//! One string as a bank of decaying phasors, one per partial (Noteahead's `ModalBassString`). A phasor keeps its phase
//! when its frequency moves, so bends, hammer-ons and pull-offs only turn the partials faster or slower. The finger
//! leaves a comb of dips at the harmonics with a node where it plucked, each pickup another where it senses.
//!
//! The partials run in lanes of eight: plain loops over fixed arrays, which the compiler turns into SSE, AVX, NEON or
//! WebAssembly SIMD.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::f64::consts::PI as PI64;

const LANES: usize = 8;
pub const MAX_PARTIALS: usize = 64;
const BLOCKS: usize = MAX_PARTIALS / LANES;
/// The most samples [`BassString::render`] takes at once.
pub const CHUNK: usize = 16;
/// [`BassString::survey`] is due every so many samples.
pub const SURVEY: usize = 64;

/// 60 dB in nepers: a T60 of T is a decay rate of this over T.
const T60: f64 = std::f64::consts::LN_10 * 3.0;
/// A long-scale bass (34").
const SCALE_MM: f64 = 864.0;
/// The pickups, from the bridge.
const NECK_MM: f64 = 155.0;
const BRIDGE_MM: f64 = 65.0;
/// How far the combs' dips are filled: a finger is no point, and the string moves in two planes.
const PLUCK_FILL: f64 = 1.0;
const PICKUP_FILL: f64 = 0.41;
const MAX_PARTIAL_HZ: f64 = 10_000.0;
/// A lifted finger stops the partials above this faster.
const MUTE_CORNER_HZ: f64 = 300.0;
/// The finger landing for the next pluck silences the last one this fast, s to −60 dB; it is dropped at −240 dB.
const LANDING_S: f64 = 0.006;
/// The pickups' weights follow a new length over this long, s.
const SLEW_S: f64 = 0.004;
/// What a hammer-on or pull-off adds, against a pluck of the same strength.
const LEGATO: f64 = 0.35;
/// The string rests below this.
const SILENCE: f32 = 1e-6;

type Lanes = [f32; LANES];

/// What the knobs mean to a string.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringSettings {
    /// Where the finger plucks, from the bridge.
    pub pluck_mm: f64,
    /// How wide the finger is: a wider one rounds off the top.
    pub finger_mm: f64,
    /// Seconds the lowest partials ring.
    pub sustain_s: f64,
    /// How much faster each hertz of a partial dies, 1/s.
    pub loss_per_hz: f64,
    /// Seconds the fundamental takes to die under a lifted finger.
    pub release_s: f64,
    pub neck: f64,
    pub bridge: f64,
}

impl Default for StringSettings {
    /// A Jazz Bass on both pickups, plucked between them.
    fn default() -> Self {
        Self {
            pluck_mm: 120.0,
            finger_mm: 10.8,
            sustain_s: 23.0,
            loss_per_hz: 0.0021,
            release_s: 0.12,
            neck: 1.0,
            bridge: 1.0,
        }
    }
}

/// One stroke, of either hand.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub hz: f64,
    pub fret: f64,
    pub inharmonicity: f64,
    pub amplitude: f64,
    /// How fast the spectrum falls: a soft pluck has fewer highs.
    pub tilt: f64,
}

#[derive(Clone, Copy, Default)]
#[repr(align(32))]
struct Block {
    re: Lanes,
    im: Lanes,
    /// One sample's rotation and decay.
    rot_re: Lanes,
    rot_im: Lanes,
    /// What the pickups make of the partial, and what that is moving to.
    weight: Lanes,
    target: Lanes,
    /// The last pluck, dying under the finger.
    tail_re: Lanes,
    tail_im: Lanes,
    tail_rot_re: Lanes,
    tail_rot_im: Lanes,
}

#[derive(Clone)]
pub struct BassString {
    fs: f64,
    settings: StringSettings,
    blocks: [Block; BLOCKS],
    /// Unbent.
    hz: [f32; MAX_PARTIALS],
    radius: [f32; MAX_PARTIALS],
    count: usize,
    /// The blocks up to the last one that still sounds.
    live: usize,
    length_mm: f64,
    ratio: f32,
    landing: f32,
    slew: f32,
    slewing: bool,
    /// Samples the tail still has.
    tail: usize,
    held: bool,
    active: bool,
}

#[inline(always)]
fn mul_add(a: f32, b: f32, c: f32) -> f32 {
    // Everywhere else a fused one is a library call.
    if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
        a.mul_add(b, c)
    } else {
        a * b + c
    }
}

/// sin(x) for |x| ≤ π/2, to about 1e-7.
#[inline(always)]
fn sin_quarter(x: f32) -> f32 {
    let z = x * x;
    let tail = 8.333_333e-3 + z * (-1.984_127e-4 + z * (2.755_732e-6 - z * 2.505_211e-8));
    x + x * z * (-1.666_666_7e-1 + z * tail)
}

/// Turns `state` one sample on.
#[inline(always)]
fn turn(re: &mut Lanes, im: &mut Lanes, rot_re: &Lanes, rot_im: &Lanes) {
    for j in 0..LANES {
        let (x, y) = (re[j], im[j]);
        re[j] = mul_add(x, rot_re[j], -(y * rot_im[j]));
        im[j] = mul_add(x, rot_im[j], y * rot_re[j]);
    }
}

fn flush(lanes: &mut Lanes) {
    for v in lanes {
        if v.abs() < 1e-18 {
            *v = 0.0;
        }
    }
}

impl BassString {
    pub fn new(fs: f64) -> Self {
        Self {
            fs,
            settings: StringSettings::default(),
            blocks: Default::default(),
            hz: [0.0; MAX_PARTIALS],
            radius: [0.0; MAX_PARTIALS],
            count: 0,
            live: 0,
            length_mm: SCALE_MM,
            ratio: 1.0,
            landing: (-T60 / (LANDING_S * fs)).exp() as f32,
            slew: (1.0 - (-1.0 / (SLEW_S * fs)).exp()) as f32,
            slewing: false,
            tail: 0,
            held: false,
            active: false,
        }
    }

    /// The decay and the pickups change under a ringing string; where the finger plucks, at the next pluck.
    pub fn set(&mut self, settings: &StringSettings) {
        let old = std::mem::replace(&mut self.settings, *settings);
        if (old.neck, old.bridge) != (settings.neck, settings.bridge) {
            self.weigh(false);
        }
        self.decay();
        self.tune();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn reset(&mut self) {
        for b in &mut self.blocks {
            (b.re, b.im) = Default::default();
            (b.tail_re, b.tail_im) = Default::default();
        }
        (self.held, self.active) = (false, false);
        (self.live, self.tail) = (0, 0);
    }

    /// Plucks the string; what it was still doing dies under the landing finger.
    pub fn pluck(&mut self, stroke: &Stroke) {
        if self.active {
            for b in &mut self.blocks {
                for j in 0..LANES {
                    b.tail_re[j] += b.re[j] * b.weight[j];
                    b.tail_im[j] += b.im[j] * b.weight[j];
                    b.tail_rot_re[j] = b.rot_re[j] * self.landing;
                    b.tail_rot_im[j] = b.rot_im[j] * self.landing;
                }
            }
            self.tail = (4.0 * LANDING_S * self.fs) as usize;
        }
        for b in &mut self.blocks {
            (b.re, b.im) = Default::default();
        }
        self.start(stroke, true, 1.0);
    }

    /// A hammer-on or a pull-off: the string rings on at its new length, with the little the finger adds.
    pub fn legato(&mut self, stroke: &Stroke) {
        self.start(stroke, false, LEGATO);
    }

    fn start(&mut self, stroke: &Stroke, plucked: bool, scale: f64) {
        (self.held, self.active) = (true, true);
        self.stop_at(stroke);
        self.weigh(plucked);
        self.decay();
        self.tune();
        let node = PI64 / self.length_mm;
        for i in 0..self.count {
            let k = (i + 1) as f64;
            let comb = (k * node * self.settings.pluck_mm).sin();
            let pluck = (comb * comb + PLUCK_FILL * PLUCK_FILL).sqrt() / k.powf(stroke.tilt);
            let width = k * node * self.settings.finger_mm;
            let finger = (-0.5 * width * width).exp();
            // Released from rest: the velocity, which the pickups sense, starts at 0.
            self.blocks[i / LANES].re[i % LANES] +=
                (stroke.amplitude * scale * pluck * finger) as f32;
        }
        self.live = if self.tail > 0 {
            BLOCKS
        } else {
            self.count.div_ceil(LANES)
        };
    }

    /// The fretting hand lifts: the string dies.
    pub fn mute(&mut self) {
        if self.held {
            self.held = false;
            self.decay();
            self.tune();
        }
    }

    /// Bends every partial by `ratio`.
    pub fn bend(&mut self, ratio: f64) {
        let ratio = ratio as f32;
        if ratio != self.ratio {
            self.ratio = ratio;
            self.tune();
        }
    }

    /// The partials of the string stopped at the stroke's fret.
    fn stop_at(&mut self, stroke: &Stroke) {
        self.length_mm = SCALE_MM * (-stroke.fret / 12.0).exp2();
        let highest = MAX_PARTIAL_HZ.min(0.45 * self.fs);
        let b = stroke.inharmonicity;
        self.count = 0;
        for i in 0..MAX_PARTIALS {
            let k = (i + 1) as f64;
            let hz = stroke.hz * k * ((1.0 + b * k * k) / (1.0 + b)).sqrt();
            if hz <= highest {
                self.hz[i] = hz as f32;
                self.count = i + 1;
            } else {
                // A shorter string can't carry it.
                let block = &mut self.blocks[i / LANES];
                (block.re[i % LANES], block.im[i % LANES]) = (0.0, 0.0);
            }
        }
    }

    fn weigh(&mut self, at_once: bool) {
        let (neck, bridge) = (self.settings.neck, self.settings.bridge);
        let fill = PICKUP_FILL * neck.hypot(bridge);
        let node = PI64 / self.length_mm;
        for i in 0..self.count {
            let k = (i + 1) as f64;
            let sensed = neck * (k * node * NECK_MM).sin() + bridge * (k * node * BRIDGE_MM).sin();
            self.blocks[i / LANES].target[i % LANES] = sensed.hypot(fill) as f32;
        }
        if at_once {
            self.blocks.iter_mut().for_each(|b| b.weight = b.target);
        }
        self.slewing = !at_once;
    }

    fn decay(&mut self) {
        let s = &self.settings;
        for i in 0..self.count {
            let hz = f64::from(self.hz[i]);
            // Up to about 130 Hz every partial rings as long; above, the losses grow with the frequency.
            let mut rate = T60 / s.sustain_s.max(0.1) + s.loss_per_hz * hz;
            if !self.held {
                rate = rate.max(T60 / s.release_s.max(0.005) * (1.0 + hz / MUTE_CORNER_HZ));
            }
            self.radius[i] = (-rate / self.fs).exp() as f32;
        }
    }

    fn tune(&mut self) {
        let step = self.ratio * TAU / self.fs as f32;
        for (i, b) in self.blocks.iter_mut().enumerate() {
            for j in 0..LANES {
                let w = self.hz[i * LANES + j] * step;
                // Bent past what the rate can carry, it goes: it would come back down as another pitch.
                let r = if w < 0.96 * PI {
                    self.radius[i * LANES + j]
                } else {
                    0.0
                };
                let w = if w < PI { w } else { PI };
                // The sine keeps its precision near 0, so low partials stay in tune.
                let folded = if w > FRAC_PI_2 { PI - w } else { w };
                b.rot_re[j] = r * sin_quarter(FRAC_PI_2 - w);
                b.rot_im[j] = r * sin_quarter(folded);
            }
        }
    }

    /// Adds the next samples, at most [`CHUNK`], into `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        if !self.active {
            return;
        }
        let mut sums = [[0.0f32; LANES]; CHUNK];
        let sums = &mut sums[..out.len()];
        for b in &mut self.blocks[..self.live] {
            let (mut re, mut im) = (b.re, b.im);
            let (rot_re, rot_im) = (b.rot_re, b.rot_im);
            if self.slewing {
                for sum in sums.iter_mut() {
                    turn(&mut re, &mut im, &rot_re, &rot_im);
                    for j in 0..LANES {
                        b.weight[j] += (b.target[j] - b.weight[j]) * self.slew;
                        sum[j] = mul_add(im[j], b.weight[j], sum[j]);
                    }
                }
            } else {
                let weight = b.weight;
                for sum in sums.iter_mut() {
                    turn(&mut re, &mut im, &rot_re, &rot_im);
                    for j in 0..LANES {
                        sum[j] = mul_add(im[j], weight[j], sum[j]);
                    }
                }
            }
            (b.re, b.im) = (re, im);
            if self.tail > 0 {
                for sum in sums.iter_mut() {
                    turn(
                        &mut b.tail_re,
                        &mut b.tail_im,
                        &b.tail_rot_re,
                        &b.tail_rot_im,
                    );
                    for j in 0..LANES {
                        sum[j] += b.tail_im[j];
                    }
                }
            }
        }
        for (x, sum) in out.iter_mut().zip(sums) {
            *x += sum.iter().sum::<f32>();
        }
    }

    /// Drops what died away: call it every [`SURVEY`] samples.
    pub fn survey(&mut self) {
        if !self.active {
            return;
        }
        if self.tail > 0 {
            self.tail = self.tail.saturating_sub(SURVEY);
            if self.tail == 0 {
                for b in &mut self.blocks {
                    (b.tail_re, b.tail_im) = Default::default();
                }
            }
        }
        let (mut energy, mut live, mut apart) = (0.0f32, 0, 0.0f32);
        for (i, b) in self.blocks[..self.live].iter_mut().enumerate() {
            let mut block = 0.0;
            for j in 0..LANES {
                block += (b.re[j].abs() + b.im[j].abs()) * b.weight[j].max(b.target[j]);
                apart = apart.max((b.target[j] - b.weight[j]).abs());
            }
            if block < 0.1 * SILENCE {
                (b.re, b.im) = Default::default();
            } else {
                live = i + 1;
            }
            energy += block;
            for lanes in [&mut b.re, &mut b.im, &mut b.tail_re, &mut b.tail_im] {
                flush(lanes);
            }
        }
        if self.slewing && apart < 1e-5 {
            self.slewing = false;
            self.blocks.iter_mut().for_each(|b| b.weight = b.target);
        }
        if self.tail == 0 {
            self.live = live;
            if energy < SILENCE {
                self.reset();
            }
        }
    }
}
