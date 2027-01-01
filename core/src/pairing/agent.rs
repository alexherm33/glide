//! Turns a user agent into something people recognise.

use super::DeviceIcon;

/// `touch` tells an iPad apart from a Mac; both send the same user agent.
pub fn describe(user_agent: &str, touch: bool) -> (String, DeviceIcon) {
    let has = |s: &str| user_agent.contains(s);
    let (name, icon) = if has("iPhone") {
        ("iPhone", DeviceIcon::Phone)
    } else if has("iPad") || (has("Macintosh") && touch) {
        ("iPad", DeviceIcon::Tablet)
    } else if has("Android") && has("Mobile") {
        ("Android", DeviceIcon::Phone)
    } else if has("Android") {
        ("Android tablet", DeviceIcon::Tablet)
    } else if has("Windows") {
        ("Windows-pc", DeviceIcon::Computer)
    } else if has("Macintosh") {
        ("Mac", DeviceIcon::Computer)
    } else if has("CrOS") {
        ("Chromebook", DeviceIcon::Computer)
    } else if has("Linux") {
        ("Linux", DeviceIcon::Computer)
    } else {
        ("Browser", DeviceIcon::Computer)
    };
    (name.into(), icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_common_devices() {
        let cases = [
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X)",
                false,
                "iPhone",
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari",
                true,
                "iPad",
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari",
                false,
                "Mac",
            ),
            (
                "Mozilla/5.0 (Linux; Android 10; K) Chrome Mobile Safari",
                true,
                "Android",
            ),
            ("curl/8", false, "Browser"),
        ];
        for (agent, touch, expected) in cases {
            assert_eq!(describe(agent, touch).0, expected);
        }
    }
}
