use super::*;

const SCREEN: Box = Box::new(0, 0, 1080, 2400);

fn node(class_name: &str) -> SourceNode {
    SourceNode {
        class_name: Some(class_name.to_string()),
        r#box: SCREEN,
        ..Default::default()
    }
}

fn text_view() -> SourceNode {
    node("android.widget.TextView")
}

fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}

/// Visits `nodes` as a tree given by indentation: each pair is its depth and the node
fn collect(nodes: &[(usize, SourceNode)], window_title: Option<&str>) -> ScreenSource {
    let mut collector = ScreenSourceCollector::new();
    let mut toolbars: Vec<usize> = Vec::new(); // depths of the app bars the next node is in
    for (depth, n) in nodes {
        while toolbars.last().is_some_and(|&d| d >= *depth) {
            toolbars.pop();
        }
        let in_toolbar = !toolbars.is_empty() || collector.toolbar(n);
        if collector.toolbar(n) {
            toolbars.push(*depth);
        }
        collector.visit(n, in_toolbar);
    }
    collector.result(window_title)
}

#[test]
fn a_browsers_page_gives_title_and_address() {
    let source = collect(
        &[
            (0, node("android.widget.FrameLayout")),
            (
                1,
                SourceNode {
                    view_id: s("toolbar"),
                    ..node("android.view.ViewGroup")
                },
            ),
            (
                2,
                SourceNode {
                    view_id: s("url_bar"),
                    text: s("kvth.github.io/mokuro-reader/#/reader/x"),
                    editable: true,
                    ..node("android.widget.EditText")
                },
            ),
            (
                1,
                SourceNode {
                    text: s("そこは魅惑の 指名キャスト"),
                    ..node(ScreenSourceCollector::WEB_VIEW)
                },
            ),
            (
                2,
                SourceNode {
                    r#box: Box::new(0, 300, 1080, 1900),
                    ..node("android.widget.Image")
                },
            ),
            (
                2,
                SourceNode {
                    text: s("無防備に"),
                    r#box: Box::new(100, 400, 300, 600),
                    ..text_view()
                },
            ),
        ],
        Some("com.google.android.apps.chrome.Main"),
    );
    assert_eq!(s("そこは魅惑の 指名キャスト"), source.title);
    assert_eq!(s("https://kvth.github.io/mokuro-reader/#/reader/x"), source.url);
    assert_eq!(vec![Box::new(0, 300, 1080, 1900)], source.pictures);
}

#[test]
fn an_apps_title_comes_from_its_app_bar_else_its_window() {
    let toolbar = || SourceNode {
        view_id: s("toolbar"),
        ..node("android.view.ViewGroup")
    };
    let text = |t: &str| SourceNode { text: s(t), ..text_view() };
    let reader = collect(
        &[
            (0, toolbar()),
            (
                1,
                SourceNode {
                    description: s("Back"),
                    ..node("android.widget.ImageButton")
                },
            ),
            (1, text("よつばと！ 1")),
            (1, text("第1話")),
            (0, text("本文")),
        ],
        Some("Reader"),
    );
    assert_eq!(s("よつばと！ 1"), reader.title);
    // Text after the app bar isn't in it
    assert_eq!(None, collect(&[(0, toolbar()), (0, text("本文"))], None).title);
    assert_eq!(s("Reader"), collect(&[(0, text("本文"))], Some("Reader")).title);
    // Class names and addresses aren't titles
    assert_eq!(None, collect(&[(0, text("本文"))], Some("com.example.MainActivity")).title);
    assert_eq!(
        None,
        collect(
            &[(
                0,
                SourceNode {
                    text: s("example.com/page"),
                    ..node(ScreenSourceCollector::WEB_VIEW)
                }
            )],
            None
        )
        .title
    );
}

#[test]
fn an_empty_address_bar_has_no_address() {
    let bar = |id: &str, text: &str, hint: bool| SourceNode {
        view_id: s(id),
        text: s(text),
        editable: true,
        hint,
        ..node("android.widget.EditText")
    };
    assert_eq!(None, collect(&[(0, bar("url_bar", "Search or type web address", true))], None).url);
    assert_eq!(
        None,
        collect(&[(0, bar("mozac_browser_toolbar_url_view", "猫 画像", false))], None).url
    );
}

#[test]
fn the_playback_time_comes_from_the_players_controls() {
    let text = |t: &str| SourceNode { text: s(t), ..text_view() };
    let seek_bar = |description: Option<&str>, state: Option<&str>| SourceNode {
        description: description.map(str::to_string),
        state: state.map(str::to_string),
        ..node("android.widget.SeekBar")
    };
    // ExoPlayer's elapsed time first, then a seek bar's description, then "elapsed / total" text
    assert_eq!(
        s("12:34"),
        collect(
            &[
                (0, text("0:05 / 23:40")),
                (0, seek_bar(Some("3:00"), None)),
                (
                    0,
                    SourceNode {
                        view_id: s("exo_position"),
                        ..text("12:34")
                    }
                ),
                (
                    0,
                    SourceNode {
                        view_id: s("exo_duration"),
                        ..text("23:40")
                    }
                ),
            ],
            None,
        )
        .playback_time
    );
    assert_eq!(
        s("1:02:03"),
        collect(&[(0, seek_bar(Some("1:02:03 of 1:30:00"), None))], None).playback_time
    );
    assert_eq!(s("4:56"), collect(&[(0, seek_bar(None, Some("4:56")))], None).playback_time);
    assert_eq!(s("0:05"), collect(&[(0, text("0:05 / 23:40"))], None).playback_time);
    // A clock, a page slider or an episode's length is no playback time
    assert_eq!(
        None,
        collect(
            &[(0, text("23:12")), (0, seek_bar(Some("Page 12 of 200"), None)), (0, text("24分"))],
            None
        )
        .playback_time
    );
}

#[test]
fn the_picture_is_the_smallest_around_the_text() {
    let page = Box::new(0, 300, 1080, 1900);
    let panel = Box::new(0, 300, 540, 900);
    let icon = Box::new(150, 450, 200, 500);
    let source = ScreenSource {
        pictures: vec![page, panel, icon],
        ..Default::default()
    };
    assert_eq!(Some(panel), source.picture_around(Some(&Box::new(100, 400, 300, 600))));
    assert_eq!(Some(page), source.picture_around(Some(&Box::new(600, 1000, 700, 1200))));
    assert_eq!(None, source.picture_around(Some(&Box::new(100, 2000, 300, 2100))));
    // All boxes: the biggest picture
    assert_eq!(Some(page), source.picture_around(None));
    assert_eq!(None, ScreenSource::default().picture_around(None));
}

#[test]
fn finds_times_as_players_show_them() {
    assert_eq!(s("12:34"), playback_time::first("12:34"));
    assert_eq!(s("0:12"), playback_time::first("elapsed time: 0:12, total time: 3:40"));
    assert_eq!(None, playback_time::first("2026-11-26"));
    assert_eq!(None, playback_time::first("123:45:678"));
    assert_eq!(s("1:02:03"), playback_time::elapsed_of_total("1:02:03 / 1:30:00"));
    assert_eq!(None, playback_time::elapsed_of_total("12:34"));
    assert_eq!(None, playback_time::elapsed_of_total("Ep. 3 12:34 / 23:40"));
}
