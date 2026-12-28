//! 12-hour and 24-hour clock text, and the roll between them.
use super::*;

/// The 12-hour clock reading of an hour from 0 to 23.
fn hour_12(hour: usize) -> (usize, &'static str) {
    let suffix = if hour < 12 { "AM" } else { "PM" };
    ((hour + 11) % 12 + 1, suffix)
}

pub(crate) fn format_hour(hour: usize, clock_24h: bool) -> String {
    if clock_24h {
        return format!("{hour:02}:00");
    }
    let (hour, suffix) = hour_12(hour);
    format!("{hour} {suffix}")
}

pub(crate) fn format_clock(hour: usize, minute: u32, second: u32, clock_24h: bool) -> String {
    if clock_24h {
        return format!("{hour:02}:{minute:02}:{second:02}");
    }
    let (hour, suffix) = hour_12(hour);
    format!("{hour}:{minute:02}:{second:02} {suffix}")
}

/// Split a `format_time` value into its date and its 12-hour and 24-hour times.
pub(crate) fn split_time(value: &str) -> Option<(&str, [String; 2])> {
    let (date, clock) = value.strip_suffix(" UTC")?.split_once(' ')?;
    let (digits, suffix) = clock.split_once(' ').unwrap_or((clock, ""));
    let mut parts = digits.split(':').map(|part| part.parse::<u32>().ok());
    let (hour, minute, second) = (parts.next()??, parts.next()??, parts.next()??);
    let hour = match suffix {
        "" => hour,
        "AM" => hour % 12,
        "PM" => hour % 12 + 12,
        _ => return None,
    } as usize;
    let both = [false, true].map(|clock_24h| format_clock(hour, minute, second, clock_24h));
    both.iter()
        .any(|text| text == clock)
        .then_some((date, both))
}

/// How far the clocks have rolled: 0 shows 12-hour times and 1 shows 24-hour.
/// Switching back midway reverses the roll, and Reduce Motion skips it.
pub(crate) fn roll_progress(
    id: &'static str,
    clock_24h: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    gpui_kit::base::transition(
        id,
        if clock_24h { 1_f32 } else { 0. },
        gpui_kit::base::Transition::new(Duration::from_millis(420)).ease(ease_in_out_cubic),
        window,
        cx,
    )
}

/// True from the first frame after a change, before anything has moved.
pub(crate) fn is_rolling(progress: f32, clock_24h: bool) -> bool {
    progress != if clock_24h { 1. } else { 0. }
}

fn text_width(text: &str, size: f32, window: &Window) -> f32 {
    let run = window.text_style().to_run(text.len());
    let text = gpui_kit::SharedString::from(text.to_owned());
    let line = window
        .text_system()
        .shape_line(text, px(size), &[run], None);
    f32::from(line.width)
}

pub(crate) enum Align {
    Left,
    Center,
    Right,
}

/// One line of a two-line strip with the 12-hour time above the 24-hour time,
/// so moving to 24-hour rolls upwards and moving back rolls downwards. The width
/// moves with it, so the text on either side never jumps. `align` pins the edge
/// that stays still, so the digits do not slide as the width changes.
pub(crate) fn roll(
    times: [String; 2],
    progress: f32,
    size: f32,
    line: f32,
    align: Align,
    window: &Window,
) -> gpui_kit::Div {
    let strip = v_flex().relative().top(px(-line * progress));
    let strip = match align {
        Align::Left => strip.items_start(),
        Align::Center => strip.items_center(),
        Align::Right => strip.items_end(),
    };
    let [from, to] = [0, 1].map(|index| text_width(&times[index], size, window));
    div()
        .flex_shrink_0()
        .w(px((from + (to - from) * progress).ceil()))
        .h(px(line))
        .text_size(px(size))
        .overflow_hidden()
        .line_height(px(line))
        .whitespace_nowrap()
        .child(strip.children(times.map(|time| div().h(px(line)).child(time))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_follow_the_chosen_clock() {
        let hours = [0, 1, 11, 12, 13, 23];
        assert_eq!(
            hours.map(|hour| format_hour(hour, false)),
            ["12 AM", "1 AM", "11 AM", "12 PM", "1 PM", "11 PM"]
        );
        assert_eq!(
            hours.map(|hour| format_hour(hour, true)),
            ["00:00", "01:00", "11:00", "12:00", "13:00", "23:00"]
        );
    }

    #[test]
    fn a_shown_time_gives_both_clocks() {
        for hour in 0..24 {
            let time = std::time::UNIX_EPOCH + Duration::from_secs(hour * 3600 + 309);
            let expected = [false, true].map(|h24| format_clock(hour as usize, 5, 9, h24));
            for clock_24h in [false, true] {
                let shown = format_time(time, clock_24h);
                assert_eq!(split_time(&shown), Some(("1970-01-01", expected.clone())));
            }
        }
        for other in ["", "2026-12-16 10:20:30", "2026-12-16 25:00 UTC", "a b UTC"] {
            assert_eq!(split_time(other), None);
        }
    }

    #[test]
    fn the_roll_starts_on_the_first_frame_and_then_stops() {
        // Just switched to 24-hour: nothing has moved, but it is already rolling.
        assert!(is_rolling(0., true) && is_rolling(0.5, true) && !is_rolling(1., true));
        assert!(is_rolling(1., false) && is_rolling(0.5, false) && !is_rolling(0., false));
    }
}
