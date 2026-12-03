use super::*;

fn marks(text: &str) -> Vec<Vec<String>> {
    find_links(text).into_iter().map(|link| link.marks).collect()
}

#[test]
fn share_marks_are_found_by_name_ignoring_case() {
    let text = "見てね https://www.instagram.com/p/abc/?igshid=MzRlODBiNWFlZA== と \
                https://youtu.be/xyz?si=AbC123&t=42 と https://example.com/?FBCLID=1&id=7";
    assert_eq!(
        marks(text),
        [vec!["igshid".to_string()], vec!["si".to_string()], vec!["FBCLID".to_string()]]
    );
    let links = find_links(text);
    assert_eq!(links[0].cleaned, "https://www.instagram.com/p/abc/");
    // `t` is a mark only on X: on YouTube it is the time to start at.
    assert_eq!(links[1].cleaned, "https://youtu.be/xyz?t=42");
    assert_eq!(links[2].cleaned, "https://example.com/?id=7");
    // The range is where the link is in the text.
    assert_eq!(&text[links[1].range.clone()], "https://youtu.be/xyz?si=AbC123&t=42");
}

#[test]
fn every_listed_mark_counts_and_a_name_is_compared_decoded() {
    for mark in TRACKING_MARKS {
        let link = format!("https://example.com/a?keep=1&{mark}=v");
        assert_eq!(marks(&link), [vec![mark.to_string()]], "{mark}");
        assert_eq!(find_links(&link)[0].cleaned, "https://example.com/a?keep=1");
    }
    // `ig%73hid` is `igshid`.
    assert_eq!(marks("https://example.com/?ig%73hid=1"), [vec!["ig%73hid".to_string()]]);
    // A value that looks like a mark is not one; a name that only starts
    // like one is not either.
    assert_eq!(marks("https://example.com/?q=fbclid&sid=3&gclidx=1"), [Vec::<String>::new()]);
}

#[test]
fn s_and_t_are_marks_on_x_and_twitter_only() {
    let text = "https://x.com/user/status/1?s=20&t=Ab-c https://mobile.twitter.com/u/status/2?t=1 \
                https://example.com/?s=search&t=2";
    let links = find_links(text);
    assert_eq!(links[0].marks, ["s", "t"]);
    assert_eq!(links[0].cleaned, "https://x.com/user/status/1");
    assert_eq!(links[1].marks, ["t"]);
    assert!(links[2].marks.is_empty());
    assert_eq!(links[2].cleaned, links[2].link);
}

#[test]
fn campaign_tags_are_reported_apart_and_kept() {
    let link = &find_links("https://example.com/?utm_source=x&UTM_Medium=social&igsh=1#top")[0];
    assert_eq!(link.marks, ["igsh"]);
    assert_eq!(link.utm, ["utm_source", "UTM_Medium"]);
    // Cleaning keeps the tags and the fragment.
    assert_eq!(link.cleaned, "https://example.com/?utm_source=x&UTM_Medium=social#top");
}

#[test]
fn cleaning_rewrites_only_the_marked_links() {
    let text = "新作です👉 https://www.instagram.com/reel/C1/?igsh=abc。\n\
                (www.example.com/page?fbclid=x&&b=2) and https://example.com/ok?b=1.";
    assert_eq!(
        clean_links(text),
        "新作です👉 https://www.instagram.com/reel/C1/。\n\
         (www.example.com/page?b=2) and https://example.com/ok?b=1."
    );
    // A text without links, or without marks, comes back as it is.
    for text in ["", "ただの文章 #タグ", "https://example.com/?a=1", "x.com/?s=1 is not a link"] {
        assert_eq!(clean_links(text), text);
    }
}

#[test]
fn odd_links_do_not_break_anything() {
    for text in [
        "https://",
        "https://?igshid=1",
        "http://example.com?",
        "https://example.com/?igshid",
        "https://example.com/?=&&=",
        "https://[::1]:8080/?si=1",
        "HTTPS://EXAMPLE.COM/?SI=1#Frag?igshid=1",
        "https://例え.jp/?igshid=1",
        "[link](https://example.com/a_(b)?fbclid=1)",
    ] {
        let cleaned = clean_links(text);
        let _ = add_utm(text, "x", "冬 セール");
        assert!(find_links(&cleaned).iter().all(|link| link.marks.is_empty()), "{text} -> {cleaned}");
    }
    assert_eq!(clean_links("http://example.com?igshid=1#a"), "http://example.com#a");
    // A mark after the `#` is part of the fragment, not of the query.
    assert_eq!(clean_links("HTTPS://EXAMPLE.COM/?SI=1#Frag?igshid=1"), "HTTPS://EXAMPLE.COM/#Frag?igshid=1");
    assert_eq!(clean_links("[link](https://example.com/a_(b)?fbclid=1)"), "[link](https://example.com/a_(b))");
}

#[test]
fn utm_tags_go_on_links_without_any() {
    let text = "Sale: https://shop.example.com/item?id=3#size and https://example.com/?utm_source=me \
                and www.example.org";
    let changes = utm_changes(text, "instagram", "Winter sale 冬");
    assert_eq!(
        changes,
        [
            UtmChange {
                before: "https://shop.example.com/item?id=3#size".into(),
                after: "https://shop.example.com/item?id=3&utm_source=instagram&utm_medium=social\
                        &utm_campaign=Winter%20sale%20%E5%86%AC#size"
                    .into(),
            },
            UtmChange {
                before: "www.example.org".into(),
                after: "www.example.org?utm_source=instagram&utm_medium=social&utm_campaign=Winter%20sale%20%E5%86%AC"
                    .into(),
            },
        ]
    );
    let added = add_utm(text, "instagram", "Winter sale 冬");
    assert!(added.contains("https://example.com/?utm_source=me "), "{added}");
    assert_eq!(utm_changes(&added, "instagram", "Winter sale 冬"), []);
    // An address with an empty query or one that ends with `&` gets no
    // second one; a `?` that ends a sentence stays after the link.
    assert_eq!(
        add_utm("https://e.com/?#f", "x", "c"),
        "https://e.com/?utm_source=x&utm_medium=social&utm_campaign=c#f"
    );
    assert_eq!(
        add_utm("Seen https://e.com/?", "x", "c"),
        "Seen https://e.com/?utm_source=x&utm_medium=social&utm_campaign=c?"
    );
    assert_eq!(
        add_utm("https://e.com/?a=1&", "x", "c&d"),
        "https://e.com/?a=1&utm_source=x&utm_medium=social&utm_campaign=c%26d"
    );
}

#[test]
fn credentials_and_tokens_in_links_are_found() {
    let secret = |link: &str| find_links(link)[0].secret;
    assert!(secret("https://user:pass@example.com/"));
    assert!(secret("https://example.com/cb?code=abc"));
    assert!(secret("https://example.com/?Access_Token=abc"));
    assert!(secret("https://bucket.s3.amazonaws.com/f?X-Amz-Signature=abc"));
    assert!(secret("https://example.com/#access_token=abc&x=1"));
    assert!(secret("https://example.com/#eyJhbGciOiJIUzI1NiJ9"));
    assert!(!secret("https://example.com/?utm_source=x&igshid=1"));
    assert!(!secret("https://example.com/docs#usage"));
    assert!(!secret("https://example.com/?keyword=a"));
}

#[test]
fn components_are_percent_encoded() {
    assert_eq!(encode_component("a-b_c.d~e"), "a-b_c.d~e");
    assert_eq!(encode_component("a b&c=d#e?f/g+h%"), "a%20b%26c%3Dd%23e%3Ff%2Fg%2Bh%25");
    assert_eq!(encode_component("改行\n"), "%E6%94%B9%E8%A1%8C%0A");
}
