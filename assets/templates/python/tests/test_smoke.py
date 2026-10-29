"""Smoke test for {{name}}."""

from {{crate}} import project_name


def test_project_name_returns_the_slug() -> None:
    assert project_name() == "{{name}}"
