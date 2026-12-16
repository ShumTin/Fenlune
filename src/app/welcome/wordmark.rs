use cpui::{FillRule, Painter, Path};

// 字标按 196 × 56 的画布绘制，基线在 47。相同字母共用笔形。
pub(super) fn draw(p: &mut Painter<'_>) {
    let mut path = Path::new();
    path.move_to(9., 22.)
        .cubic_to(1., 15., 9., 5., 24., 6.)
        .cubic_to(35., 6., 44., 11., 52., 5.)
        .cubic_to(50., 13., 43., 14., 33., 12.)
        .line_to(28., 27.)
        .cubic_to(33., 27., 36., 25., 39., 22.)
        .cubic_to(37., 28., 33., 30., 27., 30.)
        .cubic_to(23., 43., 18., 51., 8., 51.)
        .cubic_to(0., 51., 0., 43., 5., 43.)
        .cubic_to(10., 43., 6., 49., 10., 49.)
        .cubic_to(14., 49., 17., 42., 20., 30.)
        .cubic_to(16., 30., 13., 31., 11., 33.)
        .cubic_to(12., 28., 16., 27., 21., 27.)
        .cubic_to(23., 20., 25., 15., 30., 11.)
        .cubic_to(16., 8., 7., 12., 9., 22.)
        .close();
    letter_e(&mut path, 33.);
    letter_n(&mut path, 57.);
    path.move_to(88., 40.)
        .line_to(96., 12.)
        .quad_to(97., 9., 93., 9.)
        .line_to(93.5, 7.5)
        .line_to(105., 5.)
        .line_to(94.5, 41.)
        .cubic_to(93., 47., 99., 43., 101., 39.)
        .line_to(102.5, 40.)
        .cubic_to(97., 50., 85., 51., 88., 40.)
        .close();
    path.move_to(104., 28.)
        .cubic_to(109., 18., 120., 17., 117., 27.)
        .line_to(113., 40.)
        .cubic_to(111., 48., 121., 42., 124., 32.)
        .line_to(127., 21.)
        .line_to(134., 20.)
        .line_to(128., 41.)
        .cubic_to(127., 46., 131., 44., 134., 39.)
        .line_to(135.5, 40.)
        .cubic_to(130., 50., 119., 51., 121.5, 40.)
        .cubic_to(114., 52., 102., 50., 106., 38.)
        .line_to(110., 26.)
        .cubic_to(111., 22., 108., 24., 105.5, 29.)
        .close();
    letter_n(&mut path, 138.);
    letter_e(&mut path, 169.);
    p.fill_path(&path, FillRule::EvenOdd, p.theme().foreground);
}

fn letter_e(path: &mut Path, x: f32) {
    path.move_to(x + 7., 36.)
        .cubic_to(x + 5., 47., x + 14., 46., x + 20., 38.)
        .line_to(x + 21.5, 39.)
        .cubic_to(x + 13., 53., x - 3., 50., x + 1., 34.)
        .cubic_to(x + 3., 26., x + 10., 20., x + 17., 20.)
        .cubic_to(x + 27., 20., x + 25., 34., x + 7., 36.)
        .close()
        .move_to(x + 7.5, 34.)
        .cubic_to(x + 17., 32., x + 20., 22., x + 16., 22.)
        .cubic_to(x + 13., 22., x + 9., 28., x + 7.5, 34.)
        .close();
}

fn letter_n(path: &mut Path, x: f32) {
    path.move_to(x, 47.)
        .line_to(x + 5.5, 26.)
        .cubic_to(x + 6.5, 22., x + 3., 24., x + 0.5, 29.)
        .line_to(x - 1., 28.)
        .cubic_to(x + 3., 19., x + 15., 16., x + 11.5, 28.)
        .cubic_to(x + 18., 17., x + 30., 17., x + 26., 30.)
        .line_to(x + 22.5, 41.)
        .cubic_to(x + 21., 46., x + 25.5, 44., x + 28.5, 39.)
        .line_to(x + 30., 40.)
        .cubic_to(x + 25., 50., x + 13., 51., x + 16., 40.)
        .line_to(x + 20., 27.)
        .cubic_to(x + 22., 20., x + 12., 25., x + 9.5, 36.)
        .line_to(x + 6.5, 47.)
        .close();
}
