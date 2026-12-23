#!/usr/bin/env bash
# How long the Weekly page takes on a synthetic home of real size.
#   scripts/weekly-speed.sh [ROWS] [FILES]   (defaults: 25000 MoneyWiz rows, 20 export files)
# Prints seconds for: the status table (cold, a new process), the full report (cold),
# the kept report a new process shows first (`/api/weekly-kept`, once the engine has one),
# and the full report again inside one running web app (warm).
# Synthetic data only (CANARY text). Needs the built engine, sqlite3, jq and perl.
set -euo pipefail
# shellcheck source=tests/e2e/lib.sh
source "$(dirname "$0")/../tests/e2e/lib.sh"
ROWS="${1:-25000}"
FILES="${2:-20}"
TODAY=2026-12-22
[ -x "$ENGINE" ] || { echo "build the engine first: cargo build --release --manifest-path engine/Cargo.toml" >&2; exit 1; }

now() { perl -MTime::HiRes=time -e 'printf "%.3f", time'; }
# timed LABEL CMD...: runs CMD (output to $T/last), prints its seconds.
timed() {
  local label="$1" t0 t1
  shift
  t0="$(now)"
  "$@" > "$T/last"
  t1="$(now)"
  # SAVE_DIR=DIR keeps each answer (status line and JSON), to compare two builds byte for byte.
  if [ -n "${SAVE_DIR:-}" ]; then mkdir -p "$SAVE_DIR"; cp "$T/last" "$SAVE_DIR/$(echo "$label" | tr -c 'a-z0-9\n' '-').out"; fi
  printf '%-34s %7.2f s\n' "$label" "$(echo "$t1 - $t0" | bc -l)"
}
get() { "$ENGINE" web-get "$1" --today "$TODAY" --token t; }

build_home() {
  "$CLI" users add alex --province ON --display Alex > /dev/null
  A="$(home alex)"
  local db="$A/MoneyWiz.sqlite" f
  sqlite3 "$db" <<SQL
CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZNAME VARCHAR, ZCURRENCYNAME VARCHAR,
  ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZNAME5 VARCHAR, ZAMOUNT1 FLOAT,
  ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER, ZPAYEE2 INTEGER,
  ZRECIPIENTACCOUNT1 INTEGER, ZSENDERACCOUNT INTEGER, ZGID VARCHAR, ZTYPE2 INTEGER);
CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(13,'CashAccount',10,0),
  (14,'CreditCardAccount',10,0),(20,'Category',0,0),(37,'Transaction',0,0),(38,'DepositTransaction',37,0),
  (48,'WithdrawTransaction',37,0),(46,'TransferWithdrawTransaction',37,0),(45,'TransferDepositTransaction',37,0);
INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE,ZGID) VALUES
  (1,11,'Chequing','CAD',1000.0,'gacct1'),(2,14,'Visa','CAD',0.0,'gacct2'),(3,11,'Savings','CAD',500.0,'gacct3');
INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME2,ZPARENTCATEGORY,ZGID,ZTYPE2) VALUES
  (50,20,'Food',NULL,'gcat50',1),(51,20,'Groceries',50,'gcat51',1),(52,20,'Pay',NULL,'gcat52',2);
CREATE TABLE gen AS WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < $ROWS)
  SELECT i,
    1 + i % 3 AS account,
    CASE WHEN i % 7 = 0 THEN 1 ELSE -1 END AS sign,
    (500 + (i * 37) % 90000) / 100.0 AS amount,
    strftime('%s', '2024-01-01', '+' || (i % 1000) || ' days') - 978307200 + 43200 AS ts,
    'SHOP CANARY' || (i % 500) AS text
  FROM n;
INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZGID)
  SELECT 1000 + i, CASE WHEN sign > 0 THEN 38 ELSE 48 END, account, sign * amount, ts, text, 'g' || i FROM gen;
INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT)
  SELECT 1000 + i, CASE WHEN sign > 0 THEN 52 ELSE 51 END, sign * amount FROM gen WHERE i % 3 = 0;
SQL
  # The bank exports: every 13th row is missing from the bank files, so coverage has work to do.
  for f in $(seq 1 "$FILES"); do
    {
      echo "Date,Account,Description,Amount,Balance"
      sqlite3 -csv "$db" "SELECT date(ts + 978307200, 'unixepoch'),
          CASE account WHEN 1 THEN 'Chequing' WHEN 2 THEN 'Visa' ELSE 'Savings' END,
          text, printf('%.2f', sign * amount), '' FROM gen
        WHERE i % $FILES = $((f - 1)) AND i % 13 <> 0 ORDER BY ts"
    } > "$A/inbox/bank-$f.csv"
  done
  sqlite3 "$db" "DROP TABLE gen"
  printf '[moneywiz]\ndb = "%s"\nsince = "2024-06-01"\n' "$db" > "$A/cashcast.toml"
  mkdir -p "$PRIVATE/out"
  printf '{"pid": %s, "port": 1, "url": "http://127.0.0.1:1/#t=t"}' "$$" > "$PRIVATE/out/web.json"
  "$CLI" import --user alex > /dev/null 2>&1 || true
}

fresh
build_home
echo "weekly-speed: $ROWS MoneyWiz rows, $FILES export files, today $TODAY"
timed "status table, cold process" get "/api/weekly-status?user=alex"
timed "full report, cold process" get "/api/weekly?user=alex"
if head -n1 "$T/last" | grep -q '^200'; then
  if "$ENGINE" web-get "/api/weekly-kept?user=alex" --today "$TODAY" --token t | head -n1 | grep -q '^200'; then
    timed "kept report, new process" get "/api/weekly-kept?user=alex"
  else
    echo "kept report, new process          (not built yet)"
  fi
else
  echo "the full report did not answer 200: $(head -c 200 "$T/last")" >&2
fi
# The warm app: the engine's own web server (no web build), two requests in one process.
CASHCAST_ROOT="$ROOT" "$ENGINE" cli web --port 0 < /dev/null > "$T/web.log" 2>&1 &
WEB_PID=$!
E2E_PIDS+=("$WEB_PID")
for _ in $(seq 1 100); do [ -s "$PRIVATE/out/web.json" ] && grep -q '"port": [1-9][0-9][0-9]' "$PRIVATE/out/web.json" 2> /dev/null && break; sleep 0.1; done
url="$(jq -r .url "$PRIVATE/out/web.json" 2> /dev/null || true)"
if [[ "$url" =~ http://127\.0\.0\.1:([0-9]+)/#t=([A-Za-z0-9_-]+) ]]; then
  PORT="${BASH_REMATCH[1]}"; TOKEN="${BASH_REMATCH[2]}"
  timed "full report, warm app (1st)" curl -s -H "X-Cashcast-Token: $TOKEN" "http://127.0.0.1:$PORT/api/weekly?user=alex"
  timed "full report, warm app (2nd)" curl -s -H "X-Cashcast-Token: $TOKEN" "http://127.0.0.1:$PORT/api/weekly?user=alex"
else
  echo "warm app: the web app did not start here, skipped: $(head -c 200 "$T/web.log")"
fi
