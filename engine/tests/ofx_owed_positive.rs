//! Some banks write a card's owed balance as a positive `<LEDGERBAL>` in
//! their QFX download (TD did, 2026-12-06), though OFX and every other bank
//! write it negative. `[moneywiz] owed_positive` names such export accounts,
//! and the inbox flips their file balance so the card shows as owed.

use cashcast_engine::export::{Export, LoadOptions};
use cashcast_engine::{inbox, ofx};

const CARD: &str = "OFXHEADER:100\n<OFX>\n<CREDITCARDMSGSRSV1><CCSTMTTRNRS><CCSTMTRS><CURDEF>CAD\n\
    <CCACCTFROM><ACCTID>4500000000004321</CCACCTFROM>\n\
    <BANKTRANLIST>\n<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261201<TRNAMT>-42.10<FITID>C1<NAME>CANARYOWED SHOP</STMTTRN>\n\
    </BANKTRANLIST>\n<LEDGERBAL><BALAMT>250.00<DTASOF>20261205</LEDGERBAL>\n\
    </CCSTMTRS></CCSTMTTRNRS></CREDITCARDMSGSRSV1>\n</OFX>\n";

const BANK: &str = "OFXHEADER:100\n<OFX>\n<BANKMSGSRSV1><STMTTRNRS><STMTRS><CURDEF>CAD\n\
    <BANKACCTFROM><BANKID>9<ACCTID>000111228765<ACCTTYPE>CHECKING</BANKACCTFROM>\n\
    <BANKTRANLIST>\n<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261201<TRNAMT>-5.00<FITID>B1<NAME>CANARYBANK FEE</STMTTRN>\n\
    </BANKTRANLIST>\n<LEDGERBAL><BALAMT>900.00<DTASOF>20261205</LEDGERBAL>\n\
    </STMTRS></STMTTRNRS></BANKMSGSRSV1>\n</OFX>\n";

fn files() -> Vec<Export> {
    vec![
        ofx::parse(CARD, "card.qfx", &LoadOptions::default()).unwrap(),
        ofx::parse(BANK, "bank.qfx", &LoadOptions::default()).unwrap(),
    ]
}

#[test]
fn owed_positive_card_balance_is_flipped_to_owed() {
    let mut files = files();
    assert_eq!(files[0].balances["Credit card …4321"].cents, 25_000);
    let flipped = inbox::flip_owed_positive(&mut files, &["Credit card …4321".to_string()]);
    assert_eq!(flipped, 1);
    assert_eq!(files[0].balances["Credit card …4321"].cents, -25_000);
    // Rows keep their sign: only the file's balance was written the other way.
    assert_eq!(files[0].txns[0].cents, -4_210);
    // Other accounts are untouched.
    assert_eq!(files[1].balances["Checking …8765"].cents, 90_000);
}

#[test]
fn owed_positive_leaves_unlisted_and_bank_accounts_alone() {
    let mut files = files();
    let flipped = inbox::flip_owed_positive(
        &mut files,
        &[
            "Credit card …9999".to_string(),
            "Checking …8765".to_string(),
        ],
    );
    assert_eq!(flipped, 0, "only a listed card's statement balance flips");
    assert_eq!(files[0].balances["Credit card …4321"].cents, 25_000);
    assert_eq!(files[1].balances["Checking …8765"].cents, 90_000);
}

#[test]
fn loading_the_inbox_flips_a_listed_card_once() {
    let dir = std::env::temp_dir().join(format!("cashcast-owed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("card.qfx"), CARD).unwrap();
    std::fs::write(dir.join("bank.qfx"), BANK).unwrap();
    let cfg: cashcast_engine::config::Config =
        toml::from_str("[moneywiz]\nowed_positive = [\"Credit card …4321\"]\n").unwrap();
    let inbox = inbox::load_exports(&dir, &cfg).unwrap();
    let balance = |name: &str| {
        inbox
            .files
            .iter()
            .find_map(|f| f.balances.get(name))
            .unwrap()
            .cents
    };
    assert_eq!(balance("Credit card …4321"), -25_000);
    assert_eq!(balance("Checking …8765"), 90_000);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn owed_positive_is_read_from_the_moneywiz_config() {
    let cfg: cashcast_engine::config::Config =
        toml::from_str("[moneywiz]\nowed_positive = [\"Credit card …4321\"]\n").unwrap();
    assert_eq!(
        cfg.moneywiz.unwrap().owed_positive,
        vec!["Credit card …4321".to_string()]
    );
}
