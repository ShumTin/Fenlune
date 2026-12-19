use std::num::NonZeroU32;

use cpui::Ui;

use crate::app::versions::{Policy, SNAPSHOT_LIMIT, Settings};
use crate::style::{Icon, Palette};

use super::{HINT_SIZE, Panel, Target, divider, group, heading};

pub(super) const HELP: &str = "history-retention-help";
const INTERVALS: &[u32] = &[1, 3, 5, 10, 15, 30, 60];
const DURATIONS: &[u32] = &[1, 3, 7, 14, 30, 60, 90, 180, 365];
const OFF_HINT: &str = "已有版本仍可查看和恢复，按原策略到期清理。";

impl Panel {
    pub(super) fn history_settings(&mut self, ui: &mut Ui<'_>, settings: &mut Settings) {
        heading(ui, "快照与保留策略");
        group(ui, |ui| {
            let mut info = None;
            let hint = if settings.enabled {
                "成功保存后，在本机记录有变化的正文。图片只保留引用。"
            } else {
                OFF_HINT
            };
            self.setting(ui, Target::History, "保留方式", hint, |ui| {
                let mut selection = settings.enabled.then_some(settings.policy);
                let choices = [
                    (Some(Policy::Tiered), "分级保留"),
                    (Some(Policy::Fixed), "按固定时间保留"),
                    (None, "不保留"),
                ];
                let width = (182. * ui.theme().text_scale)
                    .min(ui.available_width() - ui.theme().control_height_sm - 4.);
                ui.row().gap(4).items_center().children(|ui| {
                    ui.select(&mut selection, &choices)
                        .w(width)
                        .aria_label("保留方式");
                    let response = Icon::INFO.small_button(ui, "了解保留方式").response();
                    if response.clicked() {
                        ui.open_dialog(HELP);
                    }
                    info = Some(response);
                });
                settings.enabled = selection.is_some();
                if let Some(policy) = selection {
                    settings.policy = policy;
                }
            });
            self.history_info = info;
            if settings.enabled {
                divider(ui);
                self.setting(
                    ui,
                    Target::Interval,
                    "快照间隔",
                    "从首次保存算起，每段时间只保留最后一次修改。",
                    |ui| {
                        duration(
                            ui,
                            "快照间隔",
                            &mut settings.interval_minutes,
                            INTERVALS,
                            "分钟",
                        );
                    },
                );
                divider(ui);
                let (title, hint) = match settings.policy {
                    Policy::Fixed => ("保留时间", "期限内保留每份快照"),
                    Policy::Tiered => ("最长保留时间", "较早的快照按小时、天、周精简"),
                };
                let hint = format!("{hint}，每篇最多 {SNAPSHOT_LIMIT} 份。");
                self.setting(ui, Target::Lifetime, title, &hint, |ui| {
                    duration(ui, title, settings.days(), DURATIONS, "天");
                });
            }
            divider(ui);
            ui.row().w_fill().py(12).children(|ui| {
                if ui.button("查看当前文稿历史").clicked() {
                    self.browse_history = true;
                }
            });
        });
    }

    pub(super) fn history_help(&mut self, ui: &mut Ui<'_>) {
        let height = (ui.window_size().1 - 172. - (ui.theme().text_scale - 1.).max(0.) * 100.)
            .clamp(72., 410.);
        let close = ui.dialog(HELP).title("历史版本如何保留？").children(|ui| {
            ui.scroll().w_fill().max_h(height).children(|ui| {
                ui.column().w_fill().pr(10).gap(9).children(|ui| {
                    explanation(ui, "按固定时间保留", "适合逐次查看近期修改。比如选 30 天，就保留最近 30 天内的全部快照。");
                    explanation(ui, "分级保留", "默认保留最近 24 小时的全部快照。满 24 小时后每小时留最后一份，满 7 天后每天留最后一份，满 30 天后每周留最后一份，最长 90 天。");
                    ui.text("例如，两天前同一篇文稿在 10:05、10:25、10:55 各有一份快照。按默认设置，固定保留能查看三份，分级保留只留下 10:55 那份。不同文稿分开记录，正文不会拼接。").text_size(HINT_SIZE).w_fill();
                    ui.text(format_args!("两种方式都只记录有变化的正文，每篇最多 {SNAPSHOT_LIMIT} 份。达到上限时，最早的版本会提前移除。")).text_size(HINT_SIZE).w_fill();
                    explanation(ui, "不保留", "停止记录新版本。已有版本仍可查看和恢复，按原策略到期清理。草稿恢复不受影响。");
                });
            });
            ui.row().w_fill().justify_end().children(|ui| ui.button("知道了").primary().clicked())
        });
        if close == Some(true) || ui.dialog_dismissed(HELP) {
            ui.close_dialog(HELP);
            if let Some(info) = &self.history_info {
                ui.focus(info);
            }
        }
    }
}

fn duration(ui: &mut Ui<'_>, title: &str, value: &mut NonZeroU32, presets: &[u32], unit: &str) {
    let mut options = presets
        .iter()
        .copied()
        .filter_map(NonZeroU32::new)
        .map(|n| (n, format!("{n} {unit}")))
        .collect::<Vec<_>>();
    // 保留配置中已有的正整数，打开设置页时不擅自改动实际生效的期限。
    if let Err(index) = options.binary_search_by_key(value, |option| option.0) {
        options.insert(index, (*value, format!("{value} {unit}")));
    }
    let width = (182. * ui.theme().text_scale + ui.theme().control_height_sm + 4.)
        .min(ui.available_width());
    ui.select(value, &options).w(width).aria_label(title);
}

fn explanation(ui: &mut Ui<'_>, policy: &str, detail: &str) {
    let muted = Palette::get(ui).muted;
    ui.column().w_fill().gap(3).children(|ui| {
        ui.text(policy).font_medium();
        ui.text(detail)
            .text_size(HINT_SIZE)
            .text_color(muted)
            .w_fill();
    });
}
