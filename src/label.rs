//! Small caption font, so that pictures for review need no font files.

/// Glyph cell, including one column and two rows of spacing.
pub(crate) const CELL: [usize; 2] = [6, 10];

/// Seven rows of five columns per glyph, top row first, as hex pairs. Rows 8 and 9
/// hold the tails of `g`, `j`, `p`, `q`, `y` and the comma.
const GLYPHS: &str = "\
0 0e11131519110e
1 040c040404040e
2 0e11010204081f
3 1f02040201110e
4 02060a121f0202
5 1f101e0101110e
6 0608101e11110e
7 1f010204080808
8 0e11110e11110e
9 0e11110f01020c
A 0e11111f111111
B 1e11111e11111e
C 0e11101010110e
D 1c12111111121c
E 1f10101e10101f
F 1f10101e101010
G 0e11101711110f
H 1111111f111111
I 0e04040404040e
J 0702020202120c
K 11121418141211
L 1010101010101f
M 111b1515111111
N 11111915131111
O 0e11111111110e
P 1e11111e101010
Q 0e11111115120d
R 1e11111e141211
S 0f10100e01011e
T 1f040404040404
U 1111111111110e
V 11111111110a04
W 1111111515150a
X 11110a040a1111
Y 1111110a040404
Z 1f01020408101f
a 00000e010f110f
b 10101619111e00
c 00000e1010110e
d 01010d1311110f
e 00000e111f100e
f 0609081c080808
g 00000f11110f010e
h 10101619111111
i 04000c0404040e
j 0200060202020212
k 10101214181412
l 0c04040404040e
m 00001a15151515
n 00001619111111
o 00000e1111110e
p 00001e11111e1010
q 00000f11110f0101
r 00001619101010
s 00000e100e011e
t 08081c08080906
u 0000111111130d
v 00001111110a04
w 0000111115150a
x 0000110a040a11
y 00001111110f010e
z 00001f0204081f
_ 0000000000001f
- 0000001f000000
+ 0004041f040400
. 00000000000c0c
, 00000000000c0408
: 000c0c000c0c00
! 04040404040004
% 18190204081303
( 02040808080402
) 08040202020408
/ 00010204081000
< 02040810080402
> 08040201020408
= 00001f001f0000
# 0a0a1f0a1f0a0a
@ 0e11010d15150e
* 0004150e150400
? 0e110102040004
";

/// Draw one line of text into packed RGB rows, cut at the right edge.
pub(crate) fn draw(rgb: &mut [u8], width: usize, [x, y]: [usize; 2], text: &str, color: [u8; 3]) {
    for (i, c) in text.chars().enumerate() {
        let left = x + i * CELL[0];
        if left + CELL[0] > width {
            return;
        }
        let Some(rows) = glyph(c) else { continue };
        for (dy, bits) in rows.enumerate() {
            for dx in (0..5).filter(|dx| bits & (16 >> dx) != 0) {
                let at = 3 * ((y + dy) * width + left + dx);
                if let Some(texel) = rgb.get_mut(at..at + 3) {
                    texel.copy_from_slice(&color);
                }
            }
        }
    }
}

fn glyph(c: char) -> Option<impl Iterator<Item = u8>> {
    let hex = GLYPHS
        .lines()
        .find_map(|l| l.strip_prefix(c)?.strip_prefix(' '))?;
    let digit = |b: u8| (b as char).to_digit(16).expect("glyph table") as u8;
    Some(
        hex.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(move |[high, low]| digit(*high) << 4 | digit(*low)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_character_has_a_distinct_glyph() {
        let mut seen = std::collections::HashSet::new();
        let names = ('0'..='9').chain('A'..='Z').chain('a'..='z');
        for c in names.chain("_-+.,:!%()/<>=#@*?".chars()) {
            let rows: Vec<_> = glyph(c).unwrap().collect();
            assert!((7..=8).contains(&rows.len()) && rows.iter().all(|r| *r < 32));
            assert!(seen.insert(rows), "{c}");
        }
        let mut rgb = [0; 3 * 12 * 10];
        draw(&mut rgb, 12, [0, 0], "I~long", [255; 3]);
        assert_eq!(rgb.iter().filter(|x| **x == 255).count(), 3 * 11);
    }
}
