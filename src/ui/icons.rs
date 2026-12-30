//! Clean-room inline SVG icon and illustration components matching `SPECIFICATION.md` §5.

use dioxus::prelude::*;

/// Compact `CS` brand badge (`#202B38` dark slate tile with crisp white lettering and accent bar).
#[component]
pub fn IconBrandLogo() -> Element {
    rsx! {
        svg {
            width: "28",
            height: "28",
            view_box: "0 0 28 28",
            fill: "none",
            rect { x: "0", y: "0", width: "28", height: "28", rx: "6", fill: "#202B38" }
            rect { x: "0", y: "21", width: "28", height: "2.5", fill: "#FFFFFF" }
            text {
                x: "14",
                y: "15.5",
                text_anchor: "middle",
                fill: "#FFFFFF",
                font_size: "12",
                font_weight: "700",
                font_family: "sans-serif",
                "CS"
            }
        }
    }
}

/// Confirm checkmark icon (`24x24`, `#19BCAA`) for capture toolbar.
#[component]
pub fn IconCheck() -> Element {
    rsx! {
        svg {
            width: "24",
            height: "24",
            view_box: "0 0 24 24",
            fill: "none",
            path {
                d: "M5 12.5L9.8 17.3L19.5 7.2",
                stroke: "#19BCAA",
                stroke_width: "2.6",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Cancel cross icon (`24x24`, `#FF5348`) for capture toolbar.
#[component]
pub fn IconCloseRed() -> Element {
    rsx! {
        svg {
            width: "24",
            height: "24",
            view_box: "0 0 24 24",
            fill: "none",
            path {
                d: "M6.5 6.5L17.5 17.5M17.5 6.5L6.5 17.5",
                stroke: "#FF5348",
                stroke_width: "2.4",
                stroke_linecap: "round"
            }
        }
    }
}

/// Toast exclamation indicator (`20x20`, `#FF6F6F`).
#[component]
pub fn IconErrTip() -> Element {
    rsx! {
        svg {
            width: "20",
            height: "20",
            view_box: "0 0 20 20",
            fill: "none",
            circle { cx: "10", cy: "10", r: "9", fill: "#FF6F6F" }
            rect { x: "9", y: "5", width: "2", height: "6.5", rx: "1", fill: "#FFFFFF" }
            circle { cx: "10", cy: "14", r: "1.2", fill: "#FFFFFF" }
        }
    }
}

/// Toast dismiss close button (`20x20`, `#FF6F6F`).
#[component]
pub fn IconCloseToast() -> Element {
    rsx! {
        svg {
            width: "20",
            height: "20",
            view_box: "0 0 20 20",
            fill: "none",
            path {
                d: "M5 5L15 15M15 5L5 15",
                stroke: "#FF6F6F",
                stroke_width: "1.8",
                stroke_linecap: "round"
            }
        }
    }
}

/// Folder icon (`23x20`) matching Save Path modal motif.
#[component]
pub fn IconFolder() -> Element {
    rsx! {
        svg {
            width: "23",
            height: "20",
            view_box: "0 0 24 20",
            fill: "none",
            path {
                d: "M1.5 4C1.5 2.9 2.4 2 3.5 2H9.2L11.2 4.5H20.5C21.6 4.5 22.5 5.4 22.5 6.5V16.5C22.5 17.6 21.6 18.5 20.5 18.5H3.5C2.4 18.5 1.5 17.6 1.5 16.5V4Z",
                fill: "#F5C75B"
            }
            path {
                d: "M1.5 6.5H22.5V16.5C22.5 17.6 21.6 18.5 20.5 18.5H3.5C2.4 18.5 1.5 17.6 1.5 16.5V6.5Z",
                fill: "#FAD475"
            }
        }
    }
}

/// Download completed status badge (`44x44`, `#19BCAA`).
#[component]
pub fn IconSuccessBadge() -> Element {
    rsx! {
        svg {
            width: "44",
            height: "44",
            view_box: "0 0 44 44",
            fill: "none",
            circle { cx: "22", cy: "22", r: "19", stroke: "#19BCAA", stroke_width: "4" }
            path {
                d: "M14 22.5L19.5 28L30.5 16.5",
                stroke: "#19BCAA",
                stroke_width: "4",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Download failed status badge (`44x44`, `#E02020`).
#[component]
pub fn IconWarningBadge() -> Element {
    rsx! {
        svg {
            width: "44",
            height: "44",
            view_box: "0 0 44 44",
            fill: "none",
            circle { cx: "22", cy: "22", r: "20", fill: "#E02020" }
            rect { x: "20", y: "11", width: "4", height: "13.5", rx: "2", fill: "#FFFFFF" }
            circle { cx: "22", cy: "30.5", r: "2.3", fill: "#FFFFFF" }
        }
    }
}

/// Animated teal OCR loading ring (`56x56`, `#19BCAA` matching Lottie token).
#[component]
pub fn IconOcrLoader() -> Element {
    rsx! {
        svg {
            class: "lottie-spinner",
            width: "56",
            height: "56",
            view_box: "0 0 56 56",
            fill: "none",
            circle { cx: "28", cy: "28", r: "22", stroke: "#E9F8F6", stroke_width: "5" }
            path {
                d: "M28 6A22 22 0 0 1 50 28",
                stroke: "#19BCAA",
                stroke_width: "5",
                stroke_linecap: "round"
            }
            circle { cx: "28", cy: "28", r: "8", fill: "#19BCAA", opacity: "0.2" }
        }
    }
}

/// Clean-room hero vector illustration for Home Quick-OCR Launcher (`720x300` viewport).
#[component]
pub fn HeroScannerIllustration() -> Element {
    rsx! {
        svg {
            width: "100%",
            height: "280",
            view_box: "0 0 720 300",
            fill: "none",
            // Ambient soft mint disc
            circle { cx: "110", cy: "120", r: "92", fill: "#E9F8F6" }
            circle { cx: "102", cy: "56", r: "5", fill: "#19BCAA" }
            // Laptop chassis
            rect { x: "260", y: "88", width: "268", height: "184", rx: "8", fill: "#9AD5CE" }
            rect { x: "272", y: "100", width: "244", height: "160", rx: "3", fill: "#FFFFFF" }
            // Laptop top menu bar
            rect { x: "272", y: "100", width: "244", height: "16", fill: "#156368" }
            rect { x: "186", y: "272", width: "416", height: "10", rx: "5", fill: "#86C8C1" }
            // Target photo inside crop frame
            rect { x: "338", y: "152", width: "102", height: "76", rx: "2", fill: "#F5F6F7", stroke: "#E2E8F0" }
            polygon { points: "352,216 376,178 398,216", fill: "#155E63" }
            polygon { points: "380,216 402,190 422,216", fill: "#19BCAA" }
            circle { cx: "412", cy: "174", r: "7", fill: "#EE6E52" }
            // Crop selection marquee (`#19BCAA`)
            rect { x: "326", y: "140", width: "126", height: "100", stroke: "#19BCAA", stroke_width: "2", fill: "none" }
            circle { cx: "326", cy: "140", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            circle { cx: "452", cy: "140", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            circle { cx: "326", cy: "240", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            circle { cx: "452", cy: "240", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            // Conversion directional arrow
            path {
                d: "M314 190H292M292 190L299 183M292 190L299 197",
                stroke: "#EE6E52",
                stroke_width: "2.5",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
            // Floating OCR text sheet on left
            rect { x: "118", y: "48", width: "146", height: "184", rx: "6", fill: "#FFFFFF", stroke: "#E5E7EB" }
            text { x: "136", y: "82", fill: "#19BCAA", font_size: "28", font_weight: "600", font_family: "sans-serif", "T" }
            rect { x: "168", y: "66", width: "68", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "168", y: "78", width: "44", height: "5", rx: "2.5", fill: "#CBD5E1" }
            rect { x: "136", y: "106", width: "74", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "136", y: "124", width: "104", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "136", y: "142", width: "92", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "198", y: "196", width: "36", height: "12", rx: "3", fill: "#19BCAA" }
            // Topbar zoom callout card on top-right
            rect { x: "470", y: "28", width: "164", height: "72", rx: "6", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "1.5" }
            rect { x: "471", y: "44", width: "162", height: "28", fill: "#156368" }
            rect { x: "486", y: "50", width: "18", height: "16", rx: "3", fill: "#FFFFFF" }
            text { x: "495", y: "62", text_anchor: "middle", fill: "#156368", font_size: "9", font_weight: "700", font_family: "sans-serif", "CS" }
            circle { cx: "418", cy: "108", r: "16", stroke: "#EE6E52", stroke_width: "2", stroke_dasharray: "4 3", fill: "none" }
            // Right floating image card
            rect { x: "558", y: "136", width: "68", height: "86", rx: "4", fill: "#FFFFFF", stroke: "#E5E7EB" }
            polygon { points: "568,202 586,174 602,202", fill: "#155E63" }
            polygon { points: "588,202 604,182 616,202", fill: "#19BCAA" }
            circle { cx: "602", cy: "162", r: "5.5", fill: "#EE6E52" }
        }
    }
}

/// Clean-room OS Security & Privacy permission checklist illustration (`auth.html`).
#[component]
pub fn PermissionGuideIllustration() -> Element {
    rsx! {
        svg {
            width: "100%",
            height: "240",
            view_box: "0 0 560 240",
            fill: "none",
            rect { x: "20", y: "10", width: "520", height: "220", rx: "10", fill: "#2B2D30", stroke: "#44484D" }
            circle { cx: "42", cy: "28", r: "5", fill: "#FF5F56" }
            circle { cx: "58", cy: "28", r: "5", fill: "#FFBD2E" }
            circle { cx: "74", cy: "28", r: "5", fill: "#27C93F" }
            text { x: "280", y: "33", text_anchor: "middle", fill: "#E5E7EB", font_size: "12", font_family: "sans-serif", "Security & Privacy" }
            // Sidebar list
            rect { x: "36", y: "52", width: "168", height: "160", rx: "6", fill: "#1F2124" }
            rect { x: "42", y: "110", width: "156", height: "28", rx: "4", fill: "#1D70F1" }
            text { x: "56", y: "80", fill: "#9CA3AF", font_size: "12", font_family: "sans-serif", "Camera / Storage" }
            text { x: "56", y: "129", fill: "#FFFFFF", font_size: "12", font_weight: "600", font_family: "sans-serif", "Screen Recording" }
            text { x: "56", y: "168", fill: "#9CA3AF", font_size: "12", font_family: "sans-serif", "Accessibility" }
            // Right detail pane
            rect { x: "218", y: "52", width: "306", height: "160", rx: "6", fill: "#25272A" }
            text { x: "234", y: "78", fill: "#D1D5DB", font_size: "11.5", font_family: "sans-serif", "Allow PindainApp to capture screen / camera:" }
            rect { x: "234", y: "96", width: "274", height: "42", rx: "4", fill: "#1D1F22", stroke: "#3B3F46" }
            rect { x: "248", y: "109", width: "16", height: "16", rx: "3", fill: "#19BCAA" }
            path { d: "M251 117L255 121L261 113", stroke: "#FFFFFF", stroke_width: "2", stroke_linecap: "round" }
            text { x: "276", y: "121", fill: "#FFFFFF", font_size: "13", font_weight: "600", font_family: "sans-serif", "PindainApp (CamScanner Clean-Room)" }
        }
    }
}
