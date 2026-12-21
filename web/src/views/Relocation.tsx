import { useEffect, useState } from "react";
import { TableWrap } from "../TableWrap";
import { fetchRelocation, runRelocation } from "../api";
import { friendlyDates, money, sign } from "../format";
import type { RelocationAction, RelocationData, RelocationEstimate, RelocationScenario } from "../types";

export interface RelocationApi {
  load: (user: string) => Promise<RelocationData>;
  run: (user: string, action: RelocationAction, scenario: RelocationScenario) => Promise<RelocationData>;
}

const realApi: RelocationApi = { load: fetchRelocation, run: runRelocation };
const BUSY_LABELS = {
  compare: "Comparing places…",
  save: "Saving scenario…",
  sync: "Syncing prices…",
};

const COLUMNS = [
  ["net", "Take-home"],
  ["tax", "Income tax"],
  ["payroll", "Payroll deductions"],
  ["rent", "One-bedroom rent"],
  ["spending", "Other costs"],
  ["total", "Costs with rent"],
  ["savings", "Left after costs"],
  ["delta", "Change vs. current city"],
] as const;

function Amount({
  label,
  value,
  setValue,
}: {
  label: string;
  value: number | null | undefined;
  setValue: (value: number | null) => void;
}) {
  return (
    <label className="action-field">
      {label}
      <input
        type="number"
        min="0"
        step="0.01"
        inputMode="decimal"
        value={value ?? ""}
        onChange={(event) => {
          const amount = event.currentTarget.valueAsNumber;
          setValue(Number.isFinite(amount) ? amount : null);
        }}
      />
    </label>
  );
}

function Source({ text }: { text: string }) {
  const url = text.match(/https?:\/\/[^\s<>]+/u)?.[0].replace(/[).,;]+$/, "");
  if (!url) return <>{friendlyDates(text)}</>;
  const start = text.indexOf(url);
  const label = text
    .slice(0, start)
    .trim()
    .replace(/[(:\-–—]+$/, "")
    .trim();
  const tail = text.slice(start + url.length);
  return (
    <>
      <a href={url} target="_blank" rel="noreferrer">
        {friendlyDates(label || url)}
      </a>
      {friendlyDates(label && tail.startsWith(")") ? tail.slice(1) : tail)}
    </>
  );
}

function Results({ data, changed }: { data: RelocationData; changed: boolean }) {
  return (
    <>
      <section className="panel" aria-labelledby="relocation-results">
        <div className="panel-head">
          <h3 id="relocation-results">Monthly comparison</h3>
        </div>
        <p className="muted">Estimated in CAD on {friendlyDates(data.asOf)}. A dash means a figure is unavailable.</p>
        {changed && <p className="banner">Inputs changed. Compare places to update these estimates.</p>}
        {data.notes.map((note) => (
          <p key={note} className="muted">
            <Source text={note} />
          </p>
        ))}
        <TableWrap>
          <table aria-labelledby="relocation-results">
            <thead>
              <tr>
                <th scope="col">Place</th>
                {COLUMNS.map(([key, label]) => (
                  <th scope="col" key={key} className="num">
                    {label}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.rows.map((row, index) => (
                <tr key={row.id}>
                  <td>
                    <strong>{row.place}</strong>
                    <span className="relocation-place-note muted">{row.region}</span>
                    {index === 0 && <span className="relocation-place-note muted">Current city</span>}
                    {index > 0 && data.scenario.mode === "cities" && data.scenario.estimates?.[row.id] && (
                      <span className="relocation-place-note muted">Personal estimate</span>
                    )}
                    {!row.allowed && <span className="relocation-place-note low">Outside employer limit</span>}
                  </td>
                  {COLUMNS.map(([key]) => (
                    <td key={key} className={["num", sign(row[key])].filter(Boolean).join(" ")}>
                      {key === "savings" ? <strong>{money(row[key])}</strong> : money(row[key])}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </TableWrap>
      </section>
      <section className="panel relocation-sources" aria-labelledby="relocation-sources">
        <div className="panel-head">
          <h3 id="relocation-sources">Sources and assumptions</h3>
        </div>
        {data.rows.map((row) => (
          <details key={row.id}>
            <summary>{row.place}</summary>
            <ul>
              {[...new Set([...row.sources, ...row.notes])].map((source) => (
                <li key={source}>
                  {source.startsWith("Personal estimate for ") ? friendlyDates(source) : <Source text={source} />}
                </li>
              ))}
            </ul>
          </details>
        ))}
      </section>
    </>
  );
}

function activeEstimates(estimates: RelocationScenario["estimates"]) {
  const entries = Object.entries(estimates ?? {}).filter(([, e]) => e.rent !== null || e.spending !== null);
  return entries.length ? Object.fromEntries(entries) : undefined;
}

function CityEstimates({
  cities,
  draft,
  asOf,
  onChange,
}: {
  cities: RelocationData["cities"];
  draft: RelocationScenario;
  asOf: string;
  onChange: (estimates: RelocationScenario["estimates"]) => void;
}) {
  const active = activeEstimates(draft.estimates);
  const editCity = (id: string, change: Partial<RelocationEstimate> | null) => {
    const estimates = { ...draft.estimates };
    const before = estimates[id] ?? { rent: null, spending: null, source: "", date: asOf };
    if (change === null) {
      delete estimates[id];
    } else {
      estimates[id] = { ...before, ...change };
    }
    onChange(Object.keys(estimates).length ? estimates : undefined);
  };

  return (
    <details
      onInvalid={(event) => {
        event.currentTarget.open = true;
      }}
    >
      <summary>Use your own city cost estimates</summary>
      <p className="muted">Enter monthly amounts in CAD. Leave an amount blank to use the selected cost source.</p>
      {cities
        .filter((city) => city.id !== draft.baseline)
        .map((city) => {
          const estimate = active?.[city.id];
          return (
            <fieldset key={city.id}>
              <legend>{city.place}</legend>
              <div className="relocation-fields">
                <Amount
                  label={`${city.place} rent per month (CAD)`}
                  value={estimate?.rent}
                  setValue={(rent) => editCity(city.id, { rent })}
                />
                <Amount
                  label={`${city.place} spending without rent per month (CAD)`}
                  value={estimate?.spending}
                  setValue={(spending) => editCity(city.id, { spending })}
                />
                {estimate && (
                  <>
                    <label className="action-field">
                      {city.place} source (optional)
                      <input
                        type="text"
                        value={estimate.source}
                        maxLength={100}
                        onChange={(event) => editCity(city.id, { source: event.currentTarget.value })}
                      />
                    </label>
                    <label className="action-field">
                      {city.place} estimate date
                      <input
                        type="date"
                        value={estimate.date}
                        required
                        onChange={(event) => editCity(city.id, { date: event.currentTarget.value })}
                      />
                    </label>
                    <button className="cat-btn" type="button" onClick={() => editCity(city.id, null)}>
                      Reset {city.place} estimate
                    </button>
                  </>
                )}
              </div>
            </fieldset>
          );
        })}
    </details>
  );
}

function sameEstimates(left: RelocationScenario["estimates"] = {}, right: RelocationScenario["estimates"] = {}) {
  return (
    Object.keys(left).length === Object.keys(right).length &&
    Object.entries(left).every(([id, estimate]) => {
      const other = right[id];
      return (
        other &&
        estimate.rent === other.rent &&
        estimate.spending === other.spending &&
        estimate.source === other.source &&
        estimate.date === other.date
      );
    })
  );
}

export function Relocation({ user, api = realApi }: { user: string; api?: RelocationApi }) {
  const [data, setData] = useState<RelocationData | null>(null);
  const [draft, setDraft] = useState<RelocationScenario | null>(null);
  const [busy, setBusy] = useState<RelocationAction | null>(null);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");
  const [reload, setReload] = useState(0);

  useEffect(() => {
    if (reload > 0) setError("");
    let current = true;
    api
      .load(user)
      .then((next) => {
        if (current) {
          setData(next);
          setDraft(next.scenario);
        }
      })
      .catch((error: Error) => {
        if (current) setError(error.message);
      });
    return () => {
      current = false;
    };
  }, [user, api, reload]);

  const submit = async (action: RelocationAction, scenario: RelocationScenario) => {
    setBusy(action);
    setError("");
    setStatus("");
    try {
      const next = await api.run(user, action, { ...scenario, estimates: activeEstimates(scenario.estimates) });
      setData(next);
      setDraft(next.scenario);
      if (action === "compare") setStatus("Comparison updated.");
      if (action === "save") setStatus(`Saved “${next.scenario.name}” on this device.`);
      if (action === "sync") setStatus("Price sync finished. See the comparison for source updates.");
    } catch (error) {
      setError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  const edit = (change: Partial<RelocationScenario>) => {
    setDraft((before) => (before ? { ...before, ...change, updated: undefined } : before));
    setStatus("");
  };

  return (
    <>
      <header className="page-head">
        <h2>Relocation</h2>
        <p className="lead">Compare what you could save after a move on the same salary.</p>
      </header>
      {error && (
        <p className="banner" role="alert">
          {error}
        </p>
      )}
      {data && draft ? (
        <>
          <section className="panel relocation-inputs" aria-labelledby="relocation-inputs">
            <div className="panel-head">
              <h3 id="relocation-inputs">Scenario</h3>
            </div>
            <form
              className="action-form relocation-form"
              aria-busy={Boolean(busy)}
              onSubmit={(event) => {
                event.preventDefault();
                void submit("compare", draft);
              }}
            >
              <fieldset disabled={Boolean(busy)}>
                <legend className="visually-hidden">Scenario settings</legend>
                {data.saved.length > 0 && (
                  <label className="action-field relocation-saved">
                    Open a saved scenario
                    <select
                      value=""
                      onChange={(event) => {
                        const saved = data.saved.find((scenario) => scenario.name === event.target.value);
                        if (saved) void submit("compare", saved);
                      }}
                    >
                      <option value="">Choose a scenario</option>
                      {data.saved.map((scenario) => (
                        <option key={scenario.name} value={scenario.name}>
                          {scenario.name}
                          {scenario.updated ? ` (${friendlyDates(scenario.updated)})` : ""}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <div className="relocation-fields">
                  <label className="action-field">
                    Current city
                    <select
                      value={draft.baseline}
                      onChange={(event) => {
                        if (event.currentTarget.form?.reportValidity()) edit({ baseline: event.target.value });
                      }}
                    >
                      {data.cities.map((city) => (
                        <option key={city.id} value={city.id}>
                          {city.place}, {city.region}
                        </option>
                      ))}
                    </select>
                  </label>
                  <Amount
                    label="Gross salary per year (CAD)"
                    value={draft.gross}
                    setValue={(gross) => edit({ gross })}
                  />
                  <Amount label="Current rent per month (CAD)" value={draft.rent} setValue={(rent) => edit({ rent })} />
                  <Amount
                    label="Current spending without rent per month (CAD)"
                    value={draft.spending}
                    setValue={(spending) => edit({ spending })}
                  />
                  <label className="action-field">
                    Employer allows work from
                    <select
                      value={draft.restriction}
                      onChange={(event) =>
                        edit({ restriction: event.target.value as RelocationScenario["restriction"] })
                      }
                    >
                      <option value="ON">Ontario only</option>
                      <option value="CA">Anywhere in Canada</option>
                      <option value="any">Any country in this comparison</option>
                    </select>
                  </label>
                  <label className="action-field">
                    Places to compare
                    <select
                      value={draft.mode}
                      onChange={(event) => {
                        if (!event.currentTarget.form?.reportValidity()) return;
                        const mode = event.target.value as RelocationScenario["mode"];
                        edit({
                          mode,
                          provider:
                            mode === "countries" && draft.provider === "official" ? "livingcost" : draft.provider,
                        });
                      }}
                    >
                      <option value="cities">Canadian cities</option>
                      <option value="countries">Countries (CA, UK, AU)</option>
                    </select>
                  </label>
                  <label className="action-field">
                    Cost source
                    <select
                      value={draft.provider}
                      onChange={(event) => edit({ provider: event.target.value as RelocationScenario["provider"] })}
                    >
                      {draft.mode === "cities" && <option value="official">Statistics Canada</option>}
                      <option value="numbeo">Numbeo (self-reported)</option>
                      <option value="livingcost">Livingcost.org</option>
                    </select>
                  </label>
                  <label className="action-field">
                    Scenario name
                    <input
                      type="text"
                      value={draft.name}
                      placeholder="For example, Move next year"
                      onChange={(event) => edit({ name: event.target.value })}
                    />
                  </label>
                </div>
                {draft.mode === "cities" && (
                  <CityEstimates
                    cities={data.cities}
                    draft={draft}
                    asOf={data.asOf}
                    onChange={(estimates) => edit({ estimates })}
                  />
                )}
                {draft.mode === "countries" && (
                  <details>
                    <summary>Use your own foreign tax and payroll estimates</summary>
                    <p className="muted">Enter annual amounts in CAD. Leave fields blank to use Cashcast estimates.</p>
                    <div className="relocation-fields">
                      <Amount label="UK income tax" value={draft.gbTax} setValue={(gbTax) => edit({ gbTax })} />
                      <Amount
                        label="UK payroll deductions"
                        value={draft.gbPayroll}
                        setValue={(gbPayroll) => edit({ gbPayroll })}
                      />
                      <Amount label="Australian income tax" value={draft.auTax} setValue={(auTax) => edit({ auTax })} />
                      <Amount
                        label="Australian payroll deductions"
                        value={draft.auPayroll}
                        setValue={(auPayroll) => edit({ auPayroll })}
                      />
                    </div>
                  </details>
                )}
                <div className="cat-buttons">
                  <button className="cat-btn primary" type="submit">
                    {busy === "compare" ? BUSY_LABELS.compare : "Compare places"}
                  </button>
                  <button
                    className="cat-btn"
                    type="button"
                    disabled={!draft.name.trim()}
                    onClick={(event) => {
                      if (event.currentTarget.form?.reportValidity()) void submit("save", draft);
                    }}
                  >
                    {busy === "save" ? BUSY_LABELS.save : "Save scenario"}
                  </button>
                  <button
                    className="cat-btn"
                    type="button"
                    aria-describedby="relocation-sync-note"
                    onClick={(event) => {
                      if (event.currentTarget.form?.reportValidity()) void submit("sync", draft);
                    }}
                  >
                    {busy === "sync" ? BUSY_LABELS.sync : "Sync prices"}
                  </button>
                </div>
                {data.saved.some((saved) => saved.name === draft.name.trim()) && (
                  <p className="muted">Saving under this name updates the existing scenario.</p>
                )}
                <p className="muted" id="relocation-sync-note">
                  Price sync checks Statistics Canada, Livingcost, the Bank of Canada and, with a key, Numbeo. Your
                  salary, rent and spending stay on this device.
                </p>
              </fieldset>
            </form>
            <output>{status}</output>
          </section>
          <Results
            data={data}
            changed={
              COMPARISON_FIELDS.some((key) => draft[key] !== data.scenario[key]) ||
              !sameEstimates(activeEstimates(draft.estimates), data.scenario.estimates)
            }
          />
        </>
      ) : error ? (
        <button
          className="cat-btn"
          type="button"
          onClick={() => {
            setReload((attempt) => attempt + 1);
          }}
        >
          Retry loading relocation
        </button>
      ) : (
        <output className="muted">Loading relocation…</output>
      )}
    </>
  );
}

const COMPARISON_FIELDS = [
  "gross",
  "rent",
  "spending",
  "baseline",
  "restriction",
  "provider",
  "mode",
  "gbTax",
  "gbPayroll",
  "auTax",
  "auPayroll",
] as const;
