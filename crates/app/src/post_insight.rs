//! What the app says about the posts of X it shows: how many promoted
//! posts a page hid (one line in the Log panel per page left). Pure,
//! tested without a window.

/// The Log panel's line for a page of `site` that hid `count` promoted
/// posts: the site and the number, nothing more of the address.
pub fn ads_hidden_line(site: &str, count: u32) -> String {
    let site = site.strip_prefix("www.").unwrap_or(site);
    let posts = if count == 1 { "post" } else { "posts" };
    format!("Hid {count} promoted {posts} on a page of {site}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_line_names_the_site_and_the_number_only() {
        assert_eq!(ads_hidden_line("x.com", 3), "Hid 3 promoted posts on a page of x.com.");
        assert_eq!(ads_hidden_line("www.x.com", 1), "Hid 1 promoted post on a page of x.com.");
    }
}
