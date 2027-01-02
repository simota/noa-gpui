//! Makes the bytes of the coded pixels fewer. The same letters come back over and over in
//! a window, and with them the same runs of bytes: each repetition becomes a distance and
//! a length, and all of it is written with a range coder that learns what is likely, in
//! the manner of LZMA.

/// The shortest repetition worth a distance.
const LEAST: usize = 4;
/// Earlier places with the same four bytes that are tried.
const TRIES: usize = 12;
/// A repetition this long is taken without looking for a longer one.
const ENOUGH: usize = 64;
const HASH_BITS: u32 = 15;

/// What cannot be something [`squeeze`] wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken;

/// Append `input` to `out`. The other side must be told its length.
pub fn squeeze(input: &[u8], out: &mut Vec<u8>) {
    let mut coder = Encoder::new(out);
    let mut models = Models::new();
    let mut places = Places::new(input);
    let mut at = 0;
    while at < input.len() {
        let same = common(input, at, at.wrapping_sub(models.distance));
        let (mut length, mut distance) = places.longest(at);
        // The last distance again costs next to nothing.
        let again = same >= 2 && same + 2 >= length;
        if again {
            (length, distance) = (same, models.distance);
        } else if (LEAST..ENOUGH).contains(&length) {
            places.add(at);
            // One byte later there may be a better one.
            if places.longest(at + 1).0 > length + 1 {
                length = 0;
            }
        }
        if length < 2 || (!again && length < LEAST) {
            coder.bit(&mut models.repeats[models.before], false);
            let tree = models.byte_tree(input, at);
            coder.tree(tree, 8, u32::from(input[at]));
            models.before = models.before << 1 & 3;
            places.add(at);
            at += 1;
            continue;
        }
        coder.bit(&mut models.repeats[models.before], true);
        coder.bit(&mut models.again[models.before], again);
        if !again {
            coder.number(&mut models.distances, distance as u32);
            models.distance = distance;
        }
        coder.number(&mut models.lengths, length as u32);
        models.before = models.before << 1 & 3 | 1;
        for at in at..at + length {
            places.add(at);
        }
        at += length;
    }
    coder.finish();
}

/// The `length` bytes that [`squeeze`] made into `input`.
pub fn expand(input: &[u8], length: usize) -> Result<Vec<u8>, Broken> {
    let mut coder = Decoder::new(input);
    let mut models = Models::new();
    // Grows as it fills: the length is only what the other side says.
    let mut out = Vec::new();
    while out.len() < length {
        // Past its end the input reads as zeros, which could stand for a lot.
        if coder.missing > SPARE {
            return Err(Broken);
        }
        let before = models.before;
        if !coder.bit(&mut models.repeats[before]) {
            let tree = models.byte_tree(&out, out.len());
            let byte = coder.tree(tree, 8);
            out.push(byte as u8);
            models.before = before << 1 & 3;
            continue;
        }
        if !coder.bit(&mut models.again[before]) {
            models.distance = coder.number(&mut models.distances) as usize;
        }
        let count = coder.number(&mut models.lengths) as usize;
        if count == 0
            || models.distance == 0
            || models.distance > out.len()
            || count > length - out.len()
        {
            return Err(Broken);
        }
        let from = out.len() - models.distance;
        if models.distance >= count {
            out.extend_from_within(from..from + count);
        } else {
            for at in from..from + count {
                out.push(out[at]);
            }
        }
        models.before = before << 1 & 3 | 1;
    }
    Ok(out)
}

/// How many bytes from `at` on are those from `earlier` on.
fn common(input: &[u8], at: usize, earlier: usize) -> usize {
    if earlier >= at || at >= input.len() {
        return 0;
    }
    (input[at..].iter().zip(&input[earlier..]))
        .take_while(|(a, b)| a == b)
        .count()
}

/// Where each four bytes were seen.
struct Places<'a> {
    input: &'a [u8],
    /// The last place for each hash and the one before each place, plus one.
    last: Vec<u32>,
    before: Vec<u32>,
}

impl<'a> Places<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            last: vec![0; 1 << HASH_BITS],
            before: Vec::with_capacity(input.len()),
        }
    }

    fn hash(&self, at: usize) -> Option<usize> {
        let four = self.input.get(at..)?.first_chunk()?;
        let mixed = u32::from_le_bytes(*four).wrapping_mul(0x9e37_79b1);
        Some((mixed >> (32 - HASH_BITS)) as usize)
    }

    /// Remember the place `at`: each once, in order.
    fn add(&mut self, at: usize) {
        if at != self.before.len() {
            return;
        }
        let hash = self.hash(at);
        let last = hash.map_or(0, |hash| self.last[hash]);
        self.before.push(last);
        if let Some(hash) = hash {
            self.last[hash] = at as u32 + 1;
        }
    }

    /// The longest repetition at `at` of something remembered: its length and distance.
    fn longest(&self, at: usize) -> (usize, usize) {
        let mut best = (0, 0);
        let Some(hash) = self.hash(at) else {
            return best;
        };
        let mut place = self.last[hash];
        for _ in 0..TRIES {
            let Some(earlier) = place.checked_sub(1) else {
                break;
            };
            let earlier = earlier as usize;
            // Cheaper than comparing all of it.
            if self.input.get(at + best.0) == self.input.get(earlier + best.0) {
                let length = common(self.input, at, earlier);
                if length > best.0 {
                    best = (length, at - earlier);
                }
            }
            if best.0 >= ENOUGH {
                break;
            }
            place = self.before[earlier];
        }
        best
    }
}

/// How likely a bit is 0, of 2^11.
type Chance = u16;
const CHANCE_BITS: u32 = 11;
const EVEN: Chance = 1 << (CHANCE_BITS - 1);
/// How fast a chance follows what comes.
const LEARNING: u32 = 4;

/// Chances for numbers up to 2^32: how many bits one has, and the three below its
/// highest. Those below are as likely 0 as 1.
struct Numbers {
    bits: [Chance; 64],
    high: [[Chance; 8]; 33],
}

/// What both sides learn.
struct Models {
    bytes: Vec<[Chance; 256]>,
    /// By whether the last two steps were repetitions.
    repeats: [Chance; 4],
    again: [Chance; 4],
    lengths: Numbers,
    distances: Numbers,
    before: usize,
    distance: usize,
}

impl Models {
    fn new() -> Self {
        let numbers = || Numbers {
            bits: [EVEN; 64],
            high: [[EVEN; 8]; 33],
        };
        Self {
            bytes: vec![[EVEN; 256]; 32],
            repeats: [EVEN; 4],
            again: [EVEN; 4],
            lengths: numbers(),
            distances: numbers(),
            before: 0,
            distance: 0,
        }
    }

    /// The chances for the byte at `at`, which the one before it says much about.
    fn byte_tree(&mut self, bytes: &[u8], at: usize) -> &mut [Chance; 256] {
        let before = at.checked_sub(1).map_or(0, |at| bytes[at]);
        &mut self.bytes[usize::from(before >> 3)]
    }
}

struct Encoder<'a> {
    low: u64,
    range: u32,
    /// The last byte that a carry can still change, and how many 0xff after it.
    held: u8,
    full: usize,
    first: bool,
    out: &'a mut Vec<u8>,
}

impl<'a> Encoder<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            low: 0,
            range: u32::MAX,
            held: 0,
            full: 0,
            first: true,
            out,
        }
    }

    fn bit(&mut self, chance: &mut Chance, bit: bool) {
        let bound = (self.range >> CHANCE_BITS) * u32::from(*chance);
        if bit {
            self.low += u64::from(bound);
            self.range -= bound;
        } else {
            self.range = bound;
        }
        learn(chance, bit);
        while self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
    }

    fn shift(&mut self) {
        let carry = (self.low >> 32) as u8;
        let next = (self.low >> 24) as u8;
        if next == 0xff && carry == 0 {
            self.full += 1;
        } else {
            if !self.first {
                self.out.push(self.held.wrapping_add(carry));
            }
            self.first = false;
            let full = std::mem::take(&mut self.full);
            (self.out).extend(std::iter::repeat_n(0xff_u8.wrapping_add(carry), full));
            self.held = next;
        }
        self.low = (self.low & 0x00ff_ffff) << 8;
    }

    fn tree(&mut self, tree: &mut [Chance], bits: u32, value: u32) {
        let mut node = 1;
        for shift in (0..bits).rev() {
            let bit = value >> shift & 1;
            self.bit(&mut tree[node], bit == 1);
            node = node << 1 | bit as usize;
        }
    }

    fn number(&mut self, numbers: &mut Numbers, value: u32) {
        let bits = 32 - value.leading_zeros();
        self.tree(&mut numbers.bits, 6, bits);
        let below = bits.saturating_sub(1);
        let high = below.min(3);
        let low = below - high;
        let top = value >> low & ((1 << high) - 1);
        self.tree(&mut numbers.high[bits as usize], high, top);
        for shift in (0..low).rev() {
            self.bit(&mut EVEN.clone(), value >> shift & 1 == 1);
        }
    }

    fn finish(mut self) {
        for _ in 0..5 {
            self.shift();
        }
    }
}

/// Bytes past its end a decoder may have read for what it was asked.
const SPARE: usize = 4;

struct Decoder<'a> {
    code: u32,
    range: u32,
    input: &'a [u8],
    missing: usize,
}

impl<'a> Decoder<'a> {
    fn new(input: &'a [u8]) -> Self {
        let mut decoder = Self {
            code: 0,
            range: u32::MAX,
            input,
            missing: 0,
        };
        for _ in 0..4 {
            decoder.shift();
        }
        decoder
    }

    fn shift(&mut self) {
        let next = match self.input.split_first() {
            Some((&next, rest)) => {
                self.input = rest;
                next
            }
            None => {
                self.missing += 1;
                0
            }
        };
        self.code = self.code << 8 | u32::from(next);
    }

    fn bit(&mut self, chance: &mut Chance) -> bool {
        let bound = (self.range >> CHANCE_BITS) * u32::from(*chance);
        let bit = self.code >= bound;
        if bit {
            self.code -= bound;
            self.range -= bound;
        } else {
            self.range = bound;
        }
        learn(chance, bit);
        while self.range < 1 << 24 {
            self.range <<= 8;
            self.shift();
        }
        bit
    }

    fn tree(&mut self, tree: &mut [Chance], bits: u32) -> u32 {
        let mut node = 1;
        for _ in 0..bits {
            node = node << 1 | u32::from(self.bit(&mut tree[node as usize]));
        }
        node - (1 << bits)
    }

    /// 0 for what no number has.
    fn number(&mut self, numbers: &mut Numbers) -> u32 {
        let bits = self.tree(&mut numbers.bits, 6);
        if bits == 0 || bits > 32 {
            return 0;
        }
        let below = bits - 1;
        let high = below.min(3);
        let mut value = 1 << high | self.tree(&mut numbers.high[bits as usize], high);
        for _ in 0..below - high {
            value = value << 1 | u32::from(self.bit(&mut EVEN.clone()));
        }
        value
    }
}

/// A chance stays clear of 0 and of 2^11: each bit must remain possible.
fn learn(chance: &mut Chance, bit: bool) {
    if bit {
        *chance -= *chance >> LEARNING;
    } else {
        *chance += ((1 << CHANCE_BITS) - *chance) >> LEARNING;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bytes of every kind: none, one, equal, rising, repeated with changes, and noise.
    fn samples() -> Vec<Vec<u8>> {
        let mut random = 88_172_645_463_325_252_u64;
        let mut noise = move || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random
        };
        let words: Vec<Vec<u8>> = (0..20)
            .map(|n| (0..n * 7).map(|_| noise() as u8).collect())
            .collect();
        let mut text = Vec::new();
        while text.len() < 60_000 {
            text.extend(&words[noise() as usize % words.len()]);
            text.push(noise() as u8 & 3);
        }
        vec![
            vec![],
            vec![7],
            vec![0xff; 100_000],
            (0..=255).cycle().take(5000).collect(),
            text,
            (0..50_000).map(|_| noise() as u8).collect(),
            (0..50_000).map(|_| (noise() & 0x11) as u8 * 15).collect(),
        ]
    }

    #[test]
    fn what_was_squeezed_expands_to_the_same_bytes() {
        for sample in samples() {
            let mut squeezed = vec![1, 2, 3];
            squeeze(&sample, &mut squeezed);
            assert!(expand(&squeezed[3..], sample.len()).as_ref() == Ok(&sample));
            assert!(squeezed.len() < sample.len() + sample.len() / 20 + 16);
        }
        let mut squeezed = Vec::new();
        let words = &samples()[4];
        squeeze(words, &mut squeezed);
        assert!(squeezed.len() < words.len() / 8, "{}", squeezed.len());
    }

    #[test]
    fn broken_bytes_end_without_harm() {
        for sample in samples() {
            let mut squeezed = Vec::new();
            squeeze(&sample, &mut squeezed);
            for at in (0..squeezed.len()).step_by(squeezed.len() / 50 + 1) {
                let _ = expand(&squeezed[..at], sample.len());
                let mut other = squeezed.clone();
                other[at] ^= 0x55;
                if let Ok(out) = expand(&other, sample.len()) {
                    assert_eq!(out.len(), sample.len());
                }
            }
        }
        // A few bytes cannot claim gigabytes.
        for byte in [0, 0x55, 0xff] {
            let _ = expand(&[byte; 9], 1 << 20);
        }
        assert_eq!(expand(&[], usize::MAX), Err(Broken));
    }
}
