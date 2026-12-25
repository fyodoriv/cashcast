import { html, PDF, XLSX, zip, type Files } from "../../helpers.ts";

/** Synthetic copy of the layout seen live: a "Log Off" link, a stock plan page
 * with an Overview tile whose tooltip button names it, a "My Account" link that
 * opens tabs, one shared Download menu, a custom Tax Year list with Apply, and a
 * Documents page with a timeframe list and a select-all checkbox. Names and
 * amounts are invented. */
export function etrade(opts: { sellLinks?: boolean; years?: string[]; emptyYears?: string[]; silentYears?: string[]; lateYears?: string[]; missingYears?: string[]; noticeYears?: string[]; noticeTable?: boolean; noticeText?: string; lateEmptyYears?: string[]; slowYears?: string[]; lateRequestYears?: string[]; stickyEmpty?: boolean; namedYear?: boolean } = {}): Files {
  const h = "us.etrade.com";
  const years = opts.years ?? ["2026", "2025", "2024"];
  const money = opts.sellLinks
    ? `<a href="/etx/sp/sell/start">Sell shares</a><a href="/etx/sp/exercise">Exercise options</a><a href="/etx/sp/orders">Open items</a>`
    : "";
  const stockPlan = html(
    `<nav><a href="#">Log Off</a><a href="#" onclick="return false">Overview</a><a href="#" id="ma" onclick="document.getElementById('tabs').hidden=false;return false">My Account</a></nav>
    ${money}
    <section>
      <div><div><div>Total account value <button type="button" aria-label="open tooltip for total account value">i</button></div></div><div><div><span>$99,999.99</span></div></div></div>
      <div><div><div>Current account value <button type="button" aria-label="open tooltip for current account value">i</button></div></div><div><div><span>$1,234.56</span></div></div></div>
    </section>
    <ul role="tablist" id="tabs" hidden>
      <li role="presentation"><button role="tab" type="button" onclick="pick('bh')">Benefit History</button></li>
      <li role="presentation"><button role="tab" type="button" onclick="pick('gl')">Gains &amp; Losses</button></li>
    </ul>
    <div id="bh" hidden><h3>Benefit History</h3></div>
    <div id="gl" hidden><h3>Gains &amp; Losses</h3>
      <label>Tax Year</label>
      <div><button role="combobox" type="button" id="ty" onclick="document.getElementById('lb').hidden=false"><span id="tyv">${years[0]}</span><i>arrow_drop_down</i></button>
      <ul role="listbox" id="lb" hidden>${years.map((y, i) => `<li role="presentation"><div role="option" onclick="choose('${y}')"><span>${y}</span><i class="ck">${i === 0 ? "check" : ""}</i></div></li>`).join("")}<li role="presentation"><div role="option" onclick="choose('Custom')"><span>Custom</span></div></li></ul></div>
      <button type="button" onclick="applyYear()">Apply</button>
      <div id="notice" hidden><div><i>info</i></div><div><p>${opts.noticeText ?? "CANARY-PAGE wording we do not know"}</p><div>Change the filters</div></div>${opts.noticeTable ? "<table><tr><td>row</td></tr></table>" : ""}</div>
      <p id="none" hidden>No gains or losses for this tax year</p>
    </div>
    <div id="dl" hidden><button type="button" id="dlb" onclick="document.getElementById('menu').hidden=false">Download</button>
      <ul role="menu" id="menu" hidden><li role="none"><button role="menuitem" type="button">Download Collapsed</button></li>
      <li role="none"><button role="menuitem" type="button" onclick="expanded()">Download Expanded</button></li></ul></div>`,
    `var tab='bh', applied='${years[0]}', empty=${JSON.stringify(opts.emptyYears ?? [])}, silent=${JSON.stringify(opts.silentYears ?? [])}, late=${JSON.stringify(opts.lateYears ?? [])}, missing=${JSON.stringify([...(opts.missingYears ?? []), ...(opts.noticeYears ?? [])])}, notice=${JSON.stringify(opts.noticeYears ?? [])},
      lateEmpty=${JSON.stringify(opts.lateEmptyYears ?? [])}, slow=${JSON.stringify(opts.slowYears ?? [])},
      lateRequest=${JSON.stringify(opts.lateRequestYears ?? [])}, sticky=${!!opts.stickyEmpty}, named=${!!opts.namedYear};
    function el(i){return document.getElementById(i);}
    function cur(){return document.getElementById('tyv').textContent;}
    function applyYear(){var y=cur();
      // A late empty message: the results go away, then the message comes.
      if(lateEmpty.indexOf(y)>=0){applied=y;document.getElementById('dl').hidden=true;document.getElementById('none').hidden=true;setTimeout(function(){document.getElementById('none').hidden=false},6000);return;}
      // A slow reload: the old year's results stay up until the reply is in.
      if(slow.indexOf(y)>=0){fetch('/slow-year').then(function(){applied=y;document.getElementById('none').hidden=false;document.getElementById('dlb').disabled=true;});return;}
      // The request starts late: the old year's message stays up until its reply.
      if(lateRequest.indexOf(y)>=0){setTimeout(function(){fetch('/late-year').catch(function(){}).then(function(){applied=y;el('none').hidden=true;});},600);return;}
      // Like a reload, a message that is up goes away before the next one comes.
      if(!sticky && (!el('none').hidden || !el('notice').hidden)){el('none').hidden=true;el('notice').hidden=true;el('dl').hidden=true;setTimeout(function(){show(y)},200);return;}
      show(y);}
    function show(y){
      if(named) el('none').textContent='No gains or losses for '+y;
      document.getElementById('dl').hidden=false;applied=y;document.getElementById('notice').hidden=notice.indexOf(applied)<0;document.getElementById('none').hidden=empty.indexOf(applied)<0;document.getElementById('dlb').disabled=silent.indexOf(applied)>=0||late.indexOf(applied)>=0;if(late.indexOf(applied)>=0)setTimeout(function(){document.getElementById('dlb').disabled=false},1200);document.getElementById('dlb').hidden=missing.indexOf(applied)>=0;}
    function pick(t){tab=t;document.getElementById('bh').hidden=t!=='bh';document.getElementById('gl').hidden=t!=='gl';document.getElementById('dl').hidden=false;}
    function choose(y){document.getElementById('tyv').textContent=y;document.getElementById('lb').hidden=true;var o=document.querySelectorAll('#lb .ck');for(var i=0;i<o.length;i++){o[i].textContent=o[i].parentNode.firstChild.textContent===y?'check':'';}}
    function expanded(){ if(tab==='bh') location.href='/bh.xlsx'; else if(applied===cur() && empty.indexOf(applied)<0) location.href='/gl-'+applied+'.xlsx'; }`,
  );
  const docs = html(
    `<h1>Documents</h1>
    <button type="button" aria-haspopup="listbox" onclick="document.getElementById('tf').hidden=false">Timeframe, <span id="cur">Last 90 Days</span></button>
    <ul role="listbox" id="tf" hidden><li><div role="option" onclick="pickTf('Last 90 Days')">Last 90 Days</div></li><li><div role="option" onclick="pickTf('Last 12 Months')">Last 12 Months</div></li></ul>
    <button type="submit" onclick="applied=document.getElementById('cur').textContent">Apply</button>
    <label><input type="checkbox" aria-label="Select statement one">one</label><label><input type="checkbox" aria-label="Select statement two">two</label>
    <button type="button" onclick="document.getElementById('m').hidden=false">Download</button>
    <div role="menu" id="m" hidden><button role="menuitem" type="button">Download multiple files</button>
    <button role="menuitem" type="button" onclick="if(document.querySelectorAll('input:checked').length===2 && applied==='Last 12 Months') location.href='/st.zip'">Download selections as one file</button></div>`,
    `var applied='';function pickTf(t){document.getElementById('cur').textContent=t;document.getElementById('tf').hidden=true;}`,
  );
  return {
    [`${h}/home.html`]: html(`<nav><a href="#">Log Off</a></nav><a href="/etx/sp/stockplan">Stock Plan</a>`),
    [`${h}/etx/sp/stockplan.html`]: stockPlan,
    [`${h}/etx/pxy/accountdocs.html`]: docs,
    [`${h}/etx/sp/sell/start.html`]: html("<h1>CANARY-PAGE</h1>"),
    [`${h}/etx/sp/exercise.html`]: html("<h1>CANARY-PAGE</h1>"),
    [`${h}/etx/sp/orders.html`]: html("<h1>CANARY-PAGE</h1>"),
    [`${h}/bh.xlsx`]: XLSX,
    ...Object.fromEntries(years.map((y) => [`${h}/gl-${y}.xlsx`, XLSX])),
    [`${h}/st.zip`]: zip({ "ClientStatements/Stmt Oct.pdf": PDF, "ClientStatements/Stmt Nov.pdf": PDF }),
  };
}
