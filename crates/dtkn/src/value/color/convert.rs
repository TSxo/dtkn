//! Convert colors between color spaces, as CSS Color Module Level 4 describes.
//!
//! The functions are ported from the specification's sample code:
//! <https://drafts.csswg.org/css-color-4/conversions.js>, and `hslToRgb.js` and
//! `hwbToRgb.js` in §7.1 and §8.1. Each comment names the function it ports.
//! The matrices are copied digit for digit, with fractions kept as fractions,
//! so that you can compare them with the source. The transfer functions also
//! accept values outside 0 to 1.
//!
//! Every color space converts to CIE XYZ with a D65 white point, and from there
//! to linear-light sRGB, which [WCAG 2.2's relative luminance][luminance] uses.
//!
//! [luminance]: https://www.w3.org/TR/WCAG22/#dfn-relative-luminance

use super::{ColorSpace, Component};

/// Three components.
pub type Vector = [f64; 3];

/// A 3×3 matrix, by rows.
type Matrix = [[f64; 3]; 3];

/// Multiply a matrix by a vector. Ports `multiplyMatrices`.
fn multiply(m: &Matrix, v: Vector) -> Vector {
    m.map(|row| row[2].mul_add(v[2], row[1].mul_add(v[1], row[0] * v[0])))
}

/// Apply `f` to the size of each component and keep its sign, which is how the
/// extended transfer functions treat negative values.
fn signed(v: Vector, f: impl Fn(f64) -> f64) -> Vector {
    v.map(|value| value.signum() * f(value.abs()))
}

/// The D50 white point, from its CIE x,y chromaticities. Ports `D50`.
const D50: Vector = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

/// The components as numbers. A missing component is 0, as CSS Color 4 §4.4
/// says for conversion.
pub fn numbers(components: &[Component; 3]) -> Vector {
    components.map(|component| match component {
        Component::Number(value) => value,
        Component::Missing => 0.0,
    })
}

/// Convert a color to CIE XYZ with a D65 white point.
pub fn to_xyz_d65(space: ColorSpace, c: Vector) -> Vector {
    match space {
        ColorSpace::Srgb | ColorSpace::SrgbLinear | ColorSpace::Hsl | ColorSpace::Hwb => {
            multiply(&SRGB_TO_XYZ, to_linear_srgb_family(space, c))
        }
        ColorSpace::DisplayP3 => multiply(&P3_TO_XYZ, linear_srgb(c)),
        ColorSpace::A98Rgb => multiply(&A98_TO_XYZ, linear_a98(c)),
        ColorSpace::ProphotoRgb => multiply(
            &D50_TO_D65,
            multiply(&PROPHOTO_TO_XYZ_D50, linear_prophoto(c)),
        ),
        ColorSpace::Rec2020 => multiply(&REC2020_TO_XYZ, linear_rec2020(c)),
        ColorSpace::XyzD65 => c,
        ColorSpace::XyzD50 => multiply(&D50_TO_D65, c),
        ColorSpace::Lab => multiply(&D50_TO_D65, lab_to_xyz_d50(c)),
        ColorSpace::Lch => multiply(&D50_TO_D65, lab_to_xyz_d50(polar_to_rectangular(c))),
        ColorSpace::Oklab => oklab_to_xyz_d65(c),
        ColorSpace::Oklch => oklab_to_xyz_d65(polar_to_rectangular(c)),
    }
}

/// Convert a color to linear-light sRGB. The result can be outside 0 to 1 if
/// the color is outside sRGB. sRGB, HSL, and HWB don't need to go through XYZ.
pub fn to_linear_srgb(space: ColorSpace, c: Vector) -> Vector {
    match space {
        ColorSpace::Srgb | ColorSpace::SrgbLinear | ColorSpace::Hsl | ColorSpace::Hwb => {
            to_linear_srgb_family(space, c)
        }
        _ => multiply(&XYZ_TO_SRGB, to_xyz_d65(space, c)),
    }
}

/// Convert from a color space based on sRGB to linear-light sRGB.
fn to_linear_srgb_family(space: ColorSpace, c: Vector) -> Vector {
    match space {
        ColorSpace::SrgbLinear => c,
        ColorSpace::Hsl => linear_srgb(hsl_to_srgb(c)),
        ColorSpace::Hwb => linear_srgb(hwb_to_srgb(c)),
        _ => linear_srgb(c),
    }
}

/// The relative luminance of a linear-light sRGB color, as WCAG 2.2 defines it:
/// `0.2126 R + 0.7152 G + 0.0722 B`. WCAG and [`linear_srgb`] use the same
/// threshold, 0.04045.
///
/// A color outside sRGB is not moved into it first. Its luminance is limited to
/// 0 to 1 instead.
pub fn relative_luminance([r, g, b]: Vector) -> f64 {
    0.0722f64
        .mul_add(b, 0.2126f64.mul_add(r, 0.7152 * g))
        .clamp(0.0, 1.0)
}

/// The contrast ratio of two relative luminances, from 1 to 21, as WCAG 2.2
/// defines it: `(L1 + 0.05) / (L2 + 0.05)`. `L1` is the lighter one.
pub fn contrast_ratio(a: f64, b: f64) -> f64 {
    let (lighter, darker) = if a >= b { (a, b) } else { (b, a) };

    (lighter + 0.05) / (darker + 0.05)
}

/// Convert sRGB to linear light. Ports `lin_sRGB`.
pub fn linear_srgb(c: Vector) -> Vector {
    c.map(|value| {
        if value.abs() <= 0.04045 {
            value / 12.92
        } else {
            value.signum() * ((value.abs() + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Convert linear light to sRGB. Ports `gam_sRGB`.
pub fn gamma_srgb(c: Vector) -> Vector {
    c.map(|value| {
        if value.abs() > 0.003_130_8 {
            value.signum() * 1.055f64.mul_add(value.abs().powf(1.0 / 2.4), -0.055)
        } else {
            12.92 * value
        }
    })
}

/// Convert `ProPhoto` RGB to linear light: gamma 1.8, with a small linear part.
/// Ports `lin_ProPhoto`.
fn linear_prophoto(c: Vector) -> Vector {
    const ET2: f64 = 16.0 / 512.0;

    c.map(|value| {
        if value.abs() <= ET2 {
            value / 16.0
        } else {
            value.signum() * value.abs().powf(1.8)
        }
    })
}

/// Convert Adobe RGB (1998) to linear light. Ports `lin_a98rgb`.
fn linear_a98(c: Vector) -> Vector {
    signed(c, |value| value.powf(563.0 / 256.0))
}

/// Convert Rec. 2020 to linear light with a gamma of 2.4, from Rec. ITU-R
/// BT.1886. Ports `lin_2020`.
fn linear_rec2020(c: Vector) -> Vector {
    signed(c, |value| value.powf(2.4))
}

/// Convert HSL to sRGB. The hue is in degrees, and the other two are from 0 to
/// 100. Ports `hslToRgb`.
fn hsl_to_srgb([hue, saturation, lightness]: Vector) -> Vector {
    let (saturation, lightness) = (saturation / 100.0, lightness / 100.0);

    let f = |n: f64| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        let a = saturation * lightness.min(1.0 - lightness);

        a.mul_add(-(k - 3.0).min(9.0 - k).clamp(-1.0, 1.0), lightness)
    };

    [f(0.0), f(8.0), f(4.0)]
}

/// Convert HWB to sRGB. The hue is in degrees, and the other two are from 0 to
/// 100. Ports `hwbToRgb`.
fn hwb_to_srgb([hue, whiteness, blackness]: Vector) -> Vector {
    let (white, black) = (whiteness / 100.0, blackness / 100.0);

    if white + black >= 1.0 {
        let gray = white / (white + black);
        return [gray; 3];
    }

    hsl_to_srgb([hue, 100.0, 50.0]).map(|value| value.mul_add(1.0 - white - black, white))
}

/// Convert CIE Lab to XYZ with a D50 white point. Ports `Lab_to_XYZ`.
fn lab_to_xyz_d50([lightness, a, b]: Vector) -> Vector {
    const KAPPA: f64 = 24389.0 / 27.0;
    const EPSILON: f64 = 216.0 / 24389.0;

    // Separate from L + 16, to stay precise near black.
    let lightness116 = lightness / 116.0;
    let a500 = a / 500.0;
    let b200 = b / 200.0;

    let f1 = lightness116 + 16.0 / 116.0;
    let f0 = f1 + a500;
    let f2 = f1 - b200;

    let xyz = [
        if f0.powi(3) > EPSILON {
            f0.powi(3)
        } else {
            (lightness116 + a500) * (116.0 / KAPPA)
        },
        if lightness > KAPPA * EPSILON {
            ((lightness + 16.0) / 116.0).powi(3)
        } else {
            lightness / KAPPA
        },
        if f2.powi(3) > EPSILON {
            f2.powi(3)
        } else {
            (lightness116 - b200) * (116.0 / KAPPA)
        },
    ];

    [xyz[0] * D50[0], xyz[1] * D50[1], xyz[2] * D50[2]]
}

/// Convert lightness, chroma, and hue in degrees to lightness, a, and b. Ports
/// `LCH_to_Lab` and `OKLCH_to_OKLab`.
fn polar_to_rectangular([lightness, chroma, hue]: Vector) -> Vector {
    let (sin, cos) = hue.to_radians().sin_cos();

    [lightness, chroma * cos, chroma * sin]
}

/// Convert Oklab to XYZ with a D65 white point. Ports `OKLab_to_XYZ`.
fn oklab_to_xyz_d65(oklab: Vector) -> Vector {
    let lms = multiply(&OKLAB_TO_LMS, oklab).map(|value| value.powi(3));

    multiply(&LMS_TO_XYZ, lms)
}

/// `lin_sRGB_to_XYZ`.
#[rustfmt::skip]
const SRGB_TO_XYZ: Matrix = [
    [506_752.0 / 1_228_815.0, 87_881.0 / 245_763.0, 12_673.0 / 70_218.0],
    [87_098.0 / 409_605.0, 175_762.0 / 245_763.0, 12_673.0 / 175_545.0],
    [7_918.0 / 409_605.0, 87_881.0 / 737_289.0, 1_001_167.0 / 1_053_270.0],
];

/// `XYZ_to_lin_sRGB`.
#[rustfmt::skip]
const XYZ_TO_SRGB: Matrix = [
    [12_831.0 / 3_959.0, -329.0 / 214.0, -1_974.0 / 3_959.0],
    [-851_781.0 / 878_810.0, 1_648_619.0 / 878_810.0, 36_519.0 / 878_810.0],
    [705.0 / 12_673.0, -2_585.0 / 12_673.0, 705.0 / 667.0],
];

/// `lin_P3_to_XYZ`.
#[rustfmt::skip]
const P3_TO_XYZ: Matrix = [
    [608_311.0 / 1_250_200.0, 189_793.0 / 714_400.0, 198_249.0 / 1_000_160.0],
    [35_783.0 / 156_275.0, 247_089.0 / 357_200.0, 198_249.0 / 2_500_400.0],
    [0.0 / 1.0, 32_229.0 / 714_400.0, 5_220_557.0 / 5_000_800.0],
];

/// `lin_a98rgb_to_XYZ`.
#[rustfmt::skip]
const A98_TO_XYZ: Matrix = [
    [573_536.0 / 994_567.0, 263_643.0 / 1_420_810.0, 187_206.0 / 994_567.0],
    [591_459.0 / 1_989_134.0, 6_239_551.0 / 9_945_670.0, 374_412.0 / 4_972_835.0],
    [53_769.0 / 1_989_134.0, 351_524.0 / 4_972_835.0, 4_929_758.0 / 4_972_835.0],
];

/// `lin_ProPhoto_to_XYZ`, which gives XYZ with a D50 white point. The
/// specification has it as decimals with 64-bit precision.
#[expect(
    clippy::unreadable_literal,
    clippy::excessive_precision,
    reason = "copied digit for digit from CSS Color 4, to compare with it"
)]
#[rustfmt::skip]
const PROPHOTO_TO_XYZ_D50: Matrix = [
    [0.79776664490064230, 0.13518129740053308, 0.03134773412839220],
    [0.28807482881940130, 0.71183523424187300, 0.00008993693872564],
    [0.00000000000000000, 0.00000000000000000, 0.82510460251046020],
];

/// `lin_2020_to_XYZ`.
#[rustfmt::skip]
const REC2020_TO_XYZ: Matrix = [
    [63_426_534.0 / 99_577_255.0, 20_160_776.0 / 139_408_157.0, 47_086_771.0 / 278_816_314.0],
    [26_158_966.0 / 99_577_255.0, 472_592_308.0 / 697_040_785.0, 8_267_143.0 / 139_408_157.0],
    [0.0 / 1.0, 19_567_812.0 / 697_040_785.0, 295_819_943.0 / 278_816_314.0],
];

/// `D50_to_D65`, which adapts from D50 to D65 with the Bradford method.
#[expect(
    clippy::unreadable_literal,
    reason = "copied digit for digit from CSS Color 4, to compare with it"
)]
#[rustfmt::skip]
const D50_TO_D65: Matrix = [
    [0.955473421488075, -0.02309845494876471, 0.06325924320057072],
    [-0.0283697093338637, 1.0099953980813041, 0.021041441191917323],
    [0.012314014864481998, -0.020507649298898964, 1.330365926242124],
];

/// The `OKLabtoLMS` matrix in `OKLab_to_XYZ`.
#[expect(
    clippy::unreadable_literal,
    reason = "copied digit for digit from CSS Color 4, to compare with it"
)]
#[rustfmt::skip]
const OKLAB_TO_LMS: Matrix = [
    [1.0000000000000000, 0.3963377773761749, 0.2158037573099136],
    [1.0000000000000000, -0.1055613458156586, -0.0638541728258133],
    [1.0000000000000000, -0.0894841775298119, -1.2914855480194092],
];

/// The `LMStoXYZ` matrix in `OKLab_to_XYZ`.
#[expect(
    clippy::unreadable_literal,
    clippy::excessive_precision,
    reason = "copied digit for digit from CSS Color 4, to compare with it"
)]
#[rustfmt::skip]
const LMS_TO_XYZ: Matrix = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.1122868032803170, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];

#[cfg(test)]
mod tests {
    use super::{
        A98_TO_XYZ, ColorSpace, D50_TO_D65, LMS_TO_XYZ, Matrix, OKLAB_TO_LMS, P3_TO_XYZ,
        PROPHOTO_TO_XYZ_D50, REC2020_TO_XYZ, SRGB_TO_XYZ, Vector, XYZ_TO_SRGB, contrast_ratio,
        gamma_srgb, linear_srgb, multiply, relative_luminance, to_linear_srgb, to_xyz_d65,
    };

    fn close(actual: Vector, expected: Vector, tolerance: f64) {
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| (actual - expected).abs() <= tolerance),
            "{actual:?} is not within {tolerance} of {expected:?}"
        );
    }

    fn product(a: &Matrix, b: &Matrix) -> Matrix {
        let columns = [0, 1, 2].map(|j| multiply(a, [b[0][j], b[1][j], b[2][j]]));

        [0, 1, 2].map(|i| columns.map(|column| column[i]))
    }

    fn identity(m: &Matrix, tolerance: f64) {
        for (i, row) in m.iter().enumerate() {
            let mut expected = [0.0; 3];
            expected[i] = 1.0;
            close(*row, expected, tolerance);
        }
    }

    /// Convert a color to gamma-encoded sRGB.
    fn srgb(space: ColorSpace, c: Vector) -> Vector {
        gamma_srgb(to_linear_srgb(space, c))
    }

    /// The inverse matrices in CSS Color 4, for checking that each matrix above
    /// was copied correctly.
    #[test]
    #[expect(
        clippy::unreadable_literal,
        clippy::excessive_precision,
        reason = "copied digit for digit from CSS Color 4, to compare with it"
    )]
    #[rustfmt::skip]
    fn copies_each_matrix_so_that_the_specifications_inverse_undoes_it() {
        let xyz_to_p3: Matrix = [
            [446_124.0 / 178_915.0, -333_277.0 / 357_830.0, -72_051.0 / 178_915.0],
            [-14_852.0 / 17_905.0, 63_121.0 / 35_810.0, 423.0 / 17_905.0],
            [11_844.0 / 330_415.0, -50_337.0 / 660_830.0, 316_169.0 / 330_415.0],
        ];

        let xyz_to_a98: Matrix = [
            [1_829_569.0 / 896_150.0, -506_331.0 / 896_150.0, -308_931.0 / 896_150.0],
            [-851_781.0 / 878_810.0, 1_648_619.0 / 878_810.0, 36_519.0 / 878_810.0],
            [16_779.0 / 1_248_040.0, -147_721.0 / 1_248_040.0, 1_266_979.0 / 1_248_040.0],
        ];

        let xyz_to_prophoto: Matrix = [
            [1.34578688164715830, -0.25557208737979464, -0.05110186497554526],
            [-0.54463070512490190, 1.50824774284514680, 0.02052744743642139],
            [0.00000000000000000, 0.00000000000000000, 1.21196754563894520],
        ];

        let xyz_to_2020: Matrix = [
            [30_757_411.0 / 17_917_100.0, -6_372_589.0 / 17_917_100.0, -4_539_589.0 / 17_917_100.0],
            [-19_765_991.0 / 29_648_200.0, 47_925_759.0 / 29_648_200.0, 467_509.0 / 29_648_200.0],
            [792_561.0 / 44_930_125.0, -1_921_689.0 / 44_930_125.0, 42_328_811.0 / 44_930_125.0],
        ];

        let d65_to_d50: Matrix = [
            [1.0479297925449969, 0.022946870601609652, -0.05019226628920524],
            [0.02962780877005599, 0.9904344267538799, -0.017073799063418826],
            [-0.009243040646204504, 0.015055191490298152, 0.7518742814281371],
        ];

        let xyz_to_lms: Matrix = [
            [0.8190224379967030, 0.3619062600528904, -0.1288737815209879],
            [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
            [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
        ];

        let lms_to_oklab: Matrix = [
            [0.2104542683093140, 0.7936177747023054, -0.0040720430116193],
            [1.9779985324311684, -2.4285922420485799, 0.4505937096174110],
            [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
        ];

        identity(&product(&XYZ_TO_SRGB, &SRGB_TO_XYZ), 1e-12);
        identity(&product(&xyz_to_p3, &P3_TO_XYZ), 1e-12);
        identity(&product(&xyz_to_a98, &A98_TO_XYZ), 1e-12);
        identity(&product(&xyz_to_prophoto, &PROPHOTO_TO_XYZ_D50), 1e-12);
        identity(&product(&xyz_to_2020, &REC2020_TO_XYZ), 1e-12);
        identity(&product(&d65_to_d50, &D50_TO_D65), 1e-12);
        identity(&product(&xyz_to_lms, &LMS_TO_XYZ), 1e-12);
        identity(&product(&lms_to_oklab, &OKLAB_TO_LMS), 1e-12);
    }

    /// The extremes, and two well-known grays: `#767676` just passes AA on
    /// white at 4.54:1, and `#777777` just fails at 4.48:1.
    #[test]
    fn finds_the_contrast_ratios_wcag_gives() {
        let luminance = |c: Vector| relative_luminance(linear_srgb(c));
        let gray = |byte: f64| [byte / 255.0; 3];
        let white = luminance([1.0; 3]);

        assert!((contrast_ratio(luminance([0.0; 3]), white) - 21.0).abs() < 1e-12);
        assert!((contrast_ratio(white, luminance(gray(118.0))) - 4.54).abs() < 0.005);
        assert!((contrast_ratio(luminance(gray(119.0)), white) - 4.48).abs() < 0.005);
    }

    #[test]
    fn takes_white_in_every_space_to_the_d65_white() {
        let d65 = [0.3127 / 0.3290, 1.0, (1.0 - 0.3127 - 0.3290) / 0.3290];
        let d50 = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

        let whites = [
            (ColorSpace::Srgb, [1.0, 1.0, 1.0]),
            (ColorSpace::SrgbLinear, [1.0, 1.0, 1.0]),
            (ColorSpace::Hsl, [0.0, 0.0, 100.0]),
            (ColorSpace::Hwb, [0.0, 100.0, 0.0]),
            (ColorSpace::DisplayP3, [1.0, 1.0, 1.0]),
            (ColorSpace::A98Rgb, [1.0, 1.0, 1.0]),
            (ColorSpace::ProphotoRgb, [1.0, 1.0, 1.0]),
            (ColorSpace::Rec2020, [1.0, 1.0, 1.0]),
            (ColorSpace::XyzD65, d65),
            (ColorSpace::XyzD50, d50),
            (ColorSpace::Lab, [100.0, 0.0, 0.0]),
            (ColorSpace::Lch, [100.0, 0.0, 0.0]),
            (ColorSpace::Oklab, [1.0, 0.0, 0.0]),
            (ColorSpace::Oklch, [1.0, 0.0, 0.0]),
        ];

        for (space, white) in whites {
            close(to_xyz_d65(space, white), d65, 1e-4);
            close(srgb(space, white), [1.0, 1.0, 1.0], 1e-4);
        }
    }

    /// Colors other than white show whether each transfer function is right.
    /// The expected values were worked out from the primaries and white point
    /// of each space, and not from the matrices above. The dark grays are for
    /// the parts of the functions that are straight lines.
    #[test]
    fn converts_colors_of_every_gamma_to_srgb() {
        let color = [0.5, 0.2, 0.7];

        for (space, components, expected) in [
            (ColorSpace::A98Rgb, color, [0.57752, 0.18641, 0.71847]),
            (ColorSpace::ProphotoRgb, color, [0.65200, 0.00944, 0.79802]),
            (ColorSpace::Rec2020, color, [0.55762, -0.04306, 0.71506]),
            (ColorSpace::ProphotoRgb, [0.02; 3], [0.01615; 3]),
            (ColorSpace::Lab, [0.274_174_8, 0.0, 0.0], [1.0 / 255.0; 3]),
        ] {
            close(srgb(space, components), expected, 1e-4);
        }
    }

    /// Published values for well-known colors, rounded to four or more
    /// decimals: sRGB red in Oklab, Oklch, and Lab, and Display P3 red in sRGB.
    #[test]
    fn converts_known_colors_to_srgb() {
        close(
            srgb(ColorSpace::Hsl, [120.0, 100.0, 25.0]),
            [0.0, 0.5, 0.0],
            1e-12,
        );

        close(
            srgb(ColorSpace::Hsl, [0.0, 100.0, 50.0]),
            [1.0, 0.0, 0.0],
            1e-12,
        );

        close(
            srgb(ColorSpace::Hwb, [0.0, 0.0, 0.0]),
            [1.0, 0.0, 0.0],
            1e-12,
        );

        close(
            srgb(ColorSpace::Hwb, [0.0, 60.0, 60.0]),
            [0.5, 0.5, 0.5],
            1e-12,
        );

        close(
            srgb(ColorSpace::Oklab, [0.627_955_4, 0.224_863_1, 0.125_846_3]),
            [1.0, 0.0, 0.0],
            1e-5,
        );

        close(
            srgb(ColorSpace::Oklch, [0.627_955_4, 0.257_683_3, 29.233_885]),
            [1.0, 0.0, 0.0],
            1e-5,
        );

        close(
            srgb(ColorSpace::Lab, [54.290_5, 80.804_9, 69.890_7]),
            [1.0, 0.0, 0.0],
            1e-4,
        );

        close(
            srgb(ColorSpace::DisplayP3, [1.0, 0.0, 0.0]),
            [1.093_090_9, -0.226_786_4, -0.150_138_3],
            1e-4,
        );
    }
}
