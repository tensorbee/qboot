/// Returns the project slug.
pub fn project_name() -> &'static str {
    "packet-gen001"
}

#[cfg(test)]
mod tests {
    use super::project_name;

    #[test]
    fn project_name_returns_the_slug() {
        assert_eq!(project_name(), "packet-gen001");
    }
}
