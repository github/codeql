import unittest

from javascript.generate_notices import CATALOG, dependency_inventory
from misc.notices.notices import render


class JavaScriptNoticesTest(unittest.TestCase):
    def test_inventory_follows_production_dependencies_only(self):
        package_json = {
            "dependencies": {"typescript": "5.9"},
            "devDependencies": {"@types/node": "^24"},
        }
        lock = {
            "lockfileVersion": 3,
            "packages": {
                "": {},
                "node_modules/typescript": {"version": "5.9.2"},
                "node_modules/@types/node": {"version": "24.3.1", "dev": True},
            },
        }
        inventory = dependency_inventory(package_json, lock)
        self.assertEqual(inventory, {"typescript": "5.9.2"})
        self.assertIn("Dependency: typescript", render(inventory, CATALOG))

    def test_inventory_follows_nested_transitive_dependencies(self):
        package_json = {"dependencies": {"parent": "1"}}
        lock = {
            "lockfileVersion": 3,
            "packages": {
                "": {},
                "node_modules/parent": {
                    "version": "1.0.0",
                    "dependencies": {"child": "2"},
                },
                "node_modules/parent/node_modules/child": {"version": "2.0.0"},
            },
        }
        self.assertEqual(
            dependency_inventory(package_json, lock),
            {"parent": "1.0.0", "child": "2.0.0"},
        )

    def test_missing_production_package_fails(self):
        with self.assertRaisesRegex(ValueError, "missing production dependency"):
            dependency_inventory(
                {"dependencies": {"new-package": "1"}},
                {"lockfileVersion": 3, "packages": {"": {}}},
            )

    def test_unknown_production_dependency_requires_review(self):
        inventory = {"unreviewed": "1.0"}
        with self.assertRaisesRegex(ValueError, "new distributed dependencies"):
            render(inventory, CATALOG)


if __name__ == "__main__":
    unittest.main()
