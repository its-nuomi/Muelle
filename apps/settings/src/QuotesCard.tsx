import { useState } from "react";
import type { Config, QuoteChange } from "./config";
import { Card, Row, Segmented, SubRow, Toggle } from "./controls";
import type { Texts } from "./i18n";
import { DockCardIcon } from "./visuals";

/** The dock keeps as many phrases, and as much of each (`MAX_QUOTES`). */
const MAX_QUOTES = 6;
const MAX_QUOTE_CHARS = 80;

/** The phrases written one per line, as the dock keeps them. */
export function quotesFrom(text: string): string[] {
  return text
    .split("\n")
    .map((line) => [...line.trim()].slice(0, MAX_QUOTE_CHARS).join("").trim())
    .filter(Boolean)
    .slice(0, MAX_QUOTES);
}

interface QuotesProps {
  t: Texts;
  config: Config;
  update: (patch: Partial<Config>) => void;
}

/** What turning the phrases on saves: the first time, some to show and edit. */
const turnOn = (t: Texts, config: Config, patch: Partial<Config>): Partial<Config> =>
  config.quotes?.length ? patch : { ...patch, quotes: quotesFrom(t.quotesSample) };

/** The menu bar's phrase, with the phrases themselves under it. */
export function QuotesCard({ t, config, update }: QuotesProps) {
  const on = config.menuBarQuote ?? false;
  return (
    <Card title={t.quotes}>
      <Row label={t.quotesShow} hint={t.quotesShowHint}>
        <Toggle
          label={t.quotesShow}
          checked={on}
          onChange={(menuBarQuote) => update(menuBarQuote ? turnOn(t, config, { menuBarQuote }) : { menuBarQuote })}
        />
      </Row>
      <QuoteOptions t={t} config={config} update={update} on={on} />
    </Card>
  );
}

/** The same phrases as one of the Dock's cards. */
export function DockQuoteRows({ t, config, update }: QuotesProps) {
  const on = config.dockQuote ?? false;
  return (
    <>
      <Row icon={<DockCardIcon widget="quote" config={config} sampleQuote={quotesFrom(t.quotesSample)[0]} />} label={t.dockQuote} hint={t.dockQuoteHint}>
        <Toggle
          label={t.dockQuote}
          checked={on}
          onChange={(dockQuote) => update(dockQuote ? turnOn(t, config, { dockQuote }) : { dockQuote })}
        />
      </Row>
      <QuoteOptions t={t} config={config} update={update} on={on} />
    </>
  );
}

function QuoteOptions({ t, config, update, on }: QuotesProps & { on: boolean }) {
  const quotes = config.quotes ?? [];
  return (
    <div id="quotes-settings">
      <SubRow label={t.quotesList} hint={t.quotesListHint} stacked open={on}>
        {on ? <QuotesField label={t.quotesList} saved={quotes} onSave={(quotes) => update({ quotes })} /> : null}
      </SubRow>
      <SubRow label={t.quotesChange} open={on && quotes.length > 1}>
        <Segmented<QuoteChange>
          label={t.quotesChange}
          value={config.quoteChange ?? "never"}
          options={[
            { value: "never", label: t.quotesNever },
            { value: "hourly", label: t.quotesHourly },
            { value: "daily", label: t.quotesDaily },
          ]}
          onChange={(quoteChange) => update({ quoteChange })}
        />
      </SubRow>
    </div>
  );
}

/** Keeps the text as typed: a blank line being written is not taken away. */
function QuotesField({ label, saved, onSave }: { label: string; saved: string[]; onSave: (quotes: string[]) => void }) {
  const [draft, setDraft] = useState(saved.join("\n"));
  return (
    <textarea
      className="text-input quotes-field"
      rows={MAX_QUOTES}
      dir="auto"
      aria-label={label}
      value={draft}
      onChange={(event) => {
        setDraft(event.target.value);
        onSave(quotesFrom(event.target.value));
      }}
    />
  );
}
