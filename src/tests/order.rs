use crate::db::Db;
use crate::order::{arrange, load, moved, parse, save, store};

#[test]
fn a_saved_order_comes_first_and_new_plans_join_at_the_end() {
    assert_eq!(arrange(&[1, 2, 3, 4], &[3, 1]), [3, 1, 2, 4]);
    // A plan removed since is skipped; a repeat counts once.
    assert_eq!(arrange(&[1, 2, 3], &[9, 2, 2, 1]), [2, 1, 3]);
    assert_eq!(arrange(&[1, 2, 3], &[]), [1, 2, 3]);
}

#[test]
fn a_card_moves_one_place_at_a_time() {
    assert_eq!(moved(&[1, 2, 3], 2, true), [2, 1, 3]);
    assert_eq!(moved(&[1, 2, 3], 2, false), [1, 3, 2]);
    assert_eq!(moved(&[1, 2, 3], 1, true), [1, 2, 3]);
    assert_eq!(moved(&[1, 2, 3], 3, false), [1, 2, 3]);
    assert_eq!(moved(&[1, 2, 3], 7, true), [1, 2, 3]);
}

#[test]
fn the_stored_order_reads_back_and_skips_junk() {
    assert_eq!(parse(&store(&[3, 1, 2])), [3, 1, 2]);
    assert_eq!(parse("3, 1,x,,2"), [3, 1, 2]);
    assert!(parse("").is_empty());
}

#[test]
fn the_order_is_kept_in_settings() {
    let db = Db::in_memory();
    assert!(load(&db).is_empty());
    save(&db, &[2, 1]).unwrap();
    assert_eq!(load(&db), [2, 1]);
}
