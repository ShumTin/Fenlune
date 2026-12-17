use cpui::{FillRule, Painter, Path};

// 轮廓使用起始页画布的 196 × 56 逻辑坐标，随主题填色。
pub(super) fn draw(p: &mut Painter<'_>) {
    let mut path = Path::new();
    letter_f(&mut path);
    letter_e(&mut path, 33.);
    letter_n(&mut path, 59.);
    letter_l(&mut path);
    letter_u(&mut path);
    letter_n(&mut path, 136.5);
    letter_e(&mut path, 167.5);
    p.fill_path(&path, FillRule::EvenOdd, p.theme().foreground);
}

fn letter_f(path: &mut Path) {
    path.move_to(2.5, 22.)
        .cubic_to(1., 9.5, 10., 4., 21., 4.)
        .cubic_to(34., 4., 45., 11.5, 58., 3.)
        .cubic_to(53., 12., 43., 14.5, 29.5, 11.5)
        .cubic_to(26.5, 15., 25.5, 19., 24., 25.)
        .cubic_to(28., 25., 31.5, 23., 35., 19.5)
        .cubic_to(33.5, 25., 29., 28., 23., 28.)
        .cubic_to(20., 41., 15., 52.5, 2., 52.5)
        .cubic_to(9., 48., 12., 38., 14., 28.)
        .cubic_to(10., 28.5, 6.5, 30., 4., 33.)
        .cubic_to(5., 27., 10., 25.5, 15., 25.)
        .cubic_to(17., 19., 21., 14., 26., 11.)
        .cubic_to(14., 9., 5., 14., 2.5, 22.)
        .close();
}

fn letter_e(path: &mut Path, x: f32) {
    path.move_to(x + 8., 35.)
        .cubic_to(x + 8., 44., x + 16.5, 46.5, x + 25.5, 35.5)
        .cubic_to(x + 22.5, 43.5, x + 16.5, 47.5, x + 10.5, 47.5)
        .cubic_to(x + 3.5, 47.5, x - 1.5, 41.5, x + 0.5, 32.5)
        .cubic_to(x + 2., 25.5, x + 8.5, 18.5, x + 16.5, 18.5)
        .cubic_to(x + 21.5, 18.5, x + 24.5, 21., x + 24.5, 24.5)
        .cubic_to(x + 24.5, 29.5, x + 19., 32.5, x + 8., 35.)
        .close()
        .move_to(x + 8.25, 32.75)
        .cubic_to(x + 14.5, 30.5, x + 17.5, 26., x + 17.5, 23.)
        .cubic_to(x + 17.5, 21.5, x + 17., 20.5, x + 15.5, 20.5)
        .cubic_to(x + 12.5, 20.5, x + 9.5, 25., x + 8.25, 32.75)
        .close();
}

fn letter_n(path: &mut Path, x: f32) {
    path.move_to(x, 47.)
        .line_to(x + 4.5, 26.5)
        .quad_to(x + 5.5, 22., x + 1., 22.)
        .quad_to(x + 6.5, 18.5, x + 13.5, 18.5)
        .line_to(x + 12., 25.5)
        .cubic_to(x + 15., 21.5, x + 19., 18.5, x + 23., 18.5)
        .cubic_to(x + 28., 18.5, x + 29., 22.5, x + 27.5, 28.)
        .line_to(x + 25., 37.5)
        .cubic_to(x + 23.5, 43., x + 24.5, 45., x + 27.5, 46.5)
        .cubic_to(x + 19.5, 49.5, x + 15., 46., x + 17.5, 36.)
        .line_to(x + 20., 26.5)
        .cubic_to(x + 21.5, 20.5, x + 13., 22.5, x + 10.5, 33.)
        .line_to(x + 7.5, 46.)
        .close();
}

// 小写 l 的收笔在 u 下方形成月牙，星芒与字干同向倾斜。
fn letter_l(path: &mut Path) {
    path.move_to(92.5, 9.)
        .quad_to(101., 7.5, 106., 3.)
        .cubic_to(99.5, 25., 84.5, 53.5, 120., 50.)
        .cubic_to(101., 58., 85., 48.5, 90., 28.)
        .line_to(93.5, 14.)
        .quad_to(94.5, 10.5, 92.5, 9.)
        .close()
        .move_to(111.5, 5.5)
        .quad_to(111.5, 9.8, 115.5, 11.)
        .quad_to(111.3, 11.9, 109.5, 16.5)
        .quad_to(109.5, 12.2, 105.5, 11.)
        .quad_to(109.7, 10.1, 111.5, 5.5)
        .close();
}

fn letter_u(path: &mut Path) {
    path.move_to(105.5, 22.)
        .quad_to(111., 18.5, 118.5, 18.5)
        .line_to(114.5, 36.5)
        .cubic_to(112.5, 45., 121., 44., 123.5, 33.)
        .line_to(126.5, 20.)
        .line_to(134.5, 18.5)
        .line_to(130., 39.5)
        .quad_to(129., 44., 133.5, 44.)
        .quad_to(128.5, 47.5, 121., 47.5)
        .line_to(122.5, 40.5)
        .cubic_to(119.5, 44.5, 115.5, 47.5, 111.5, 47.5)
        .cubic_to(106.5, 47.5, 105., 43.5, 106.5, 38.)
        .line_to(109., 26.5)
        .quad_to(110., 22., 105.5, 22.)
        .close();
}
