//! A row the sync matched is never "absent from the bank". Synthetic rows only.

use std::collections::HashSet;

use cashcast_engine::moneywiz::{self, Account, MwTxn, Store};

fn row(pk: i64, date: &str, cents: i64) -> MwTxn {
    MwTxn {
        pk,
        account: 1,
        entity: "WithdrawTransaction".into(),
        date: date.parse().unwrap(),
        cents,
        text: format!("CANARYSHOP{pk}"),
        memo: String::new(),
        category: Vec::new(),
        category_kind: None,
        fixed_amount: false,
        split: false,
        other_account: None,
        holding: None,
        gid: format!("g{pk}"),
        pending: false,
    }
}

fn store(txns: Vec<MwTxn>) -> Store {
    Store {
        file_name: "MoneyWiz.sqlite".into(),
        layout: String::new(),
        accounts: vec![Account {
            pk: 1,
            name: "CANARYA".into(),
            kind: "BankChequeAccount".into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: "ga".into(),
            archived: false,
            net_worth: true,
        }],
        txns,
        categories: Vec::new(),
        category_types: Default::default(),
        category_nodes: Default::default(),
        path_kinds: Default::default(),
        category_links: Default::default(),
        trades: Default::default(),
        holdings: Default::default(),
    }
}

#[test]
fn a_row_the_sync_matched_is_never_called_absent() {
    // Row 1: other cents than the bank (50.00 against 49.80). Row 2: the bank
    // posted it four days later. Row 3: no bank row at all.
    let s = store(vec![
        row(1, "2026-04-10", -5000),
        row(2, "2026-04-16", -7700),
        row(3, "2026-04-20", -3300),
    ]);
    let home = std::env::temp_dir().join(format!("cashcast-absent-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("bank.csv"),
        "Date,Account,Description,Amount,Balance\n\
         2026-04-01,CANARYA,CANARYFIRST,-1.00,\n\
         2026-04-10,CANARYA,CANARYSHOP1,-49.80,\n\
         2026-04-20,CANARYA,CANARYSHOP2,-77.00,\n\
         2026-04-30,CANARYA,CANARYLAST,-2.00,\n",
    )
    .unwrap();
    let cfg = cashcast_engine::config::parse("").unwrap();
    let inbox = cashcast_engine::inbox::load_exports(&home, &cfg).unwrap();
    let plan = moneywiz::plan(&s, &inbox, None).unwrap();
    let matched: HashSet<i64> = plan
        .accounts
        .iter()
        .flat_map(|a| {
            let fixed = a.fix.iter().map(|&(pk, _)| pk);
            a.matched_mw.iter().copied().chain(fixed)
        })
        .collect();
    assert!(
        matched.contains(&1) && matched.contains(&2),
        "the fixture must be matched by the sync: {matched:?}"
    );
    let absent = cashcast_engine::moneywiz_absence::absent_rows(&s, &inbox, &plan);
    assert_eq!(absent, HashSet::from([3]));
    let _ = std::fs::remove_dir_all(&home);
}
