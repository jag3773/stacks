pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn attr(text: &str) -> String {
    escape(text).replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_markup_and_only_attributes_escape_quotes() {
        assert_eq!(super::escape("a<b&c>\"d\""), "a&lt;b&amp;c&gt;\"d\"");
        assert_eq!(super::attr("a<b&c>\"d\""), "a&lt;b&amp;c&gt;&quot;d&quot;");
        assert_eq!(super::escape("&amp;"), "&amp;amp;");
    }
}
