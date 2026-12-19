use cpui::{Key, Response, Ui};
use fenlune_editor::EditorCore;

// 即时段落要到下一轮布局才写回全文，在实际接收输入的控件上识别输入和组词边界。
pub(super) fn observe(core: &mut EditorCore, ui: &Ui<'_>, field: &Response) {
    let input = ui.input();
    if input.pressed || input.keys.iter().any(|key| *key != Key::Space) {
        core.split();
    }
    if !field.focused() {
        return;
    }
    match (core.composing(), input.preedit.is_empty()) {
        (false, false) => core.begin_composition(),
        (true, true) => core.end_composition(),
        (false, true)
            if field.changed()
                && !field.pasted()
                && !input.text.is_empty()
                && !input.text.contains('\n') =>
        {
            core.typing(ui.elapsed());
        }
        _ => {}
    }
}
