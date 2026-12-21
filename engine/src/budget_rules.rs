//! Rules for which spending groups cashcast may propose a budget for.
//!
//! Owner rule: never propose or write a food budget (decision 0020).
//! Spending reports may still show food spending; only a budget proposal
//! leaves it out. Every proposal path (the strategy `budget` section and
//! `moneywiz budgets`) asks this module, so the excluded group has one name
//! and one place.

/// Words that mark a food group (matched in lowercase inside a top-level
/// category name): food, dining, groceries, restaurants, eating out.
pub const FOOD_BUDGET_WORDS: &[&str] = &["food", "dining", "grocer", "restaurant", "eating out"];

/// The line a proposal prints when it left a food group out.
pub const FOOD_BUDGET_NOTE: &str =
    "Cashcast never proposes a budget for food, dining, groceries or eating out.";

/// True when this top-level category is a food group.
pub fn is_food_group(category: &str) -> bool {
    let low = category.to_lowercase();
    FOOD_BUDGET_WORDS.iter().any(|w| low.contains(w))
}

#[cfg(test)]
mod tests {
    use super::is_food_group;

    #[test]
    fn food_groups_are_found_by_word_in_any_case() {
        for name in [
            "Food",
            "Food & Dining",
            "GROCERIES",
            "Eating Out",
            "Restaurants",
        ] {
            assert!(is_food_group(name), "{name}");
        }
        for name in ["Leisure", "Travel", "Home", "Gifts", "Health"] {
            assert!(!is_food_group(name), "{name}");
        }
    }
}
