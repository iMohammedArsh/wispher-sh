<script lang="ts">
  // What Hams can do, as a list of switches on the left and the real Mac app, drawn in HTML, on the right.
  // Pick a feature and the app window shows that screen. The words come from content.ts.
  import { BOARD, BOARD_OPEN, FRAMES, SWITCHES, type Frame } from "../lib/content";
  import Pair from "./Pair.svelte";
  import Words from "./Words.svelte";

  const sw = (id: string) => SWITCHES.find((s) => s.id === id)!;
  const polish = sw("polish");
  const note = (FRAMES.find((f): f is Extract<Frame, { note: unknown }> => "note" in f))!.note;
  const sample = (sw("polish").show as { raw: string; text: string });

  const TABS = [
    { id: "styles", title: sw("styles").says, text: sw("styles").then, side: "Styles" },
    { id: "dict", title: sw("learn").says, text: sw("learn").then, side: "Dictionary" },
    { id: "notes", title: sw("notes").says, text: sw("notes").then, side: "Notes" },
    {
      id: "history",
      title: "Keep every dictation",
      text: "History keeps what was heard next to what was written, for every app you talked into today. Search it, copy one again, or rewrite it as an email.",
      side: "History",
    },
    { id: "polish", title: polish.says, text: polish.then, side: "Settings" },
    { id: "lang", title: sw("languages").says, text: sw("languages").then, side: "Settings" },
  ];
  const SIDE = ["Home", "History", "Notes", "Dictionary", "Styles", "Settings"];

  let tab = $state("styles");
  let open = $state(BOARD_OPEN);
  const side = $derived(TABS.find((t) => t.id === tab)!.side);

  function keys(e: KeyboardEvent) {
    const i = TABS.findIndex((t) => t.id === tab);
    const to = e.key === "ArrowDown" || e.key === "ArrowRight" ? i + 1 : e.key === "ArrowUp" || e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    tab = TABS[(to + TABS.length) % TABS.length].id;
    document.getElementById(`t-${tab}`)?.focus();
  }

  const mail = BOARD.find((r) => r.app === "Mail")!;
  const PROVIDERS = [
    ["Gemini", "Your key"],
    ["OpenAI", "Your key"],
    ["Anthropic", "Your key"],
    ["Groq", "Your key"],
    ["OpenRouter", "Your key"],
    ["Ollama", "On this Mac"],
  ];
  const LANGS = ["Malay", "Hindi", "Tamil", "Arabic", "Spanish", "French", "Chinese"];
</script>

<section id="features" aria-labelledby="features-title">
  <div class="wrap">
    <span class="eyebrow" data-reveal>Make it yours</span>
    <h2 id="features-title" style="max-width: 18ch"><Words text="Switch on what you need." /></h2>
    <div class="feat-grid">
      <div class="tabs" role="tablist" aria-label="Features" aria-orientation="vertical" data-reveal>
        {#each TABS as t (t.id)}
          <button
            type="button"
            class="tab"
            role="tab"
            id="t-{t.id}"
            aria-selected={tab === t.id}
            aria-controls="p-{t.id}"
            tabindex={tab === t.id ? 0 : -1}
            onclick={() => (tab = t.id)}
            onkeydown={keys}
          >
            <b>{t.title}</b><span>{t.text}</span>
          </button>
        {/each}
      </div>

      <div class="app">
        <div class="side" aria-hidden="true">
          <div class="dots"><i></i><i></i><i></i></div>
          {#each SIDE as item (item)}
            <div class="it" class:on={item === side}>{item}{#if item === "Dictionary"} <span class="badge">2</span>{/if}</div>
          {/each}
        </div>
        <div class="main">
          <div class="panel" id="p-styles" role="tabpanel" aria-labelledby="t-styles" hidden={tab !== "styles"}>
            <h3>Styles</h3>
            <p class="sub">How Hams writes in each app.</p>
            <div class="rows">
              <div class="row"><span class="ico">M</span><span class="name">Mail</span><span class="meta"><span class="tag on">Email</span><span class="tag on">AI polish</span></span></div>
              <div class="row"><span class="ico">S</span><span class="name">Slack</span><span class="meta"><span class="tag on">Message</span><span class="tag on">AI polish</span></span></div>
              <div class="row"><span class="ico">C</span><span class="name">Cursor</span><span class="meta"><span class="tag">Code</span><span class="tag">Says what you said</span></span></div>
              <div class="row"><span class="ico">N</span><span class="name">Notion</span><span class="meta"><span class="tag on">Document</span><span class="tag on">AI polish</span></span></div>
            </div>
            <div class="sect">Try the Email style</div>
            <Pair raw={mail.raw} text={mail.text} />
          </div>

          <div class="panel" id="p-dict" role="tabpanel" aria-labelledby="t-dict" hidden={tab !== "dict"}>
            <h3>Dictionary</h3>
            <p class="sub">Words Hams should spell your way.</p>
            <div class="sect">Suggestions</div>
            <div class="rows">
              <div class="row sugg"><span class="from">tory</span><span class="arrow">→</span><span class="to">Tauri</span><span class="meta"><span class="mini-btn pri">Add</span><span class="mini-btn">Dismiss</span></span></div>
              <div class="row sugg"><span class="from">pree ya</span><span class="arrow">→</span><span class="to">Priya</span><span class="meta"><span class="mini-btn pri">Add</span><span class="mini-btn">Dismiss</span></span></div>
            </div>
            <div class="sect">Your words</div>
            <div class="words"><span>Hams</span><span>Whisper</span><span>Svelte</span><span>Malayalam</span><span>Cloudflare</span><span>Ollama</span></div>
            <div class="callout">Hams only suggests a spelling after you fix it yourself in History. It never changes your dictionary on its own.</div>
          </div>

          <div class="panel" id="p-notes" role="tabpanel" aria-labelledby="t-notes" hidden={tab !== "notes"}>
            <h3>Notes</h3>
            <p class="sub">Long talks, kept and summarised.</p>
            <div class="note-title">{note.title}</div>
            <div class="note-meta"><span class="tag on">Meeting</span><span>38 min</span><span>Design review</span></div>
            <div class="note-sec">
              <div class="sect">Key points</div>
              <ul><li>{note.points[0]}</li></ul>
            </div>
            <div class="note-sec">
              <div class="sect">Action items</div>
              <ul>{#each note.points.slice(1) as point (point)}<li>{point}</li>{/each}</ul>
            </div>
            <div class="note-sec">
              <div class="sect">Transcript</div>
              <div class="transcript">Okay, so the main thing for Thursday is that the overlay has to feel finished. Priya, can you send the draft notes tonight? Yes, and I’ll move the launch from Tuesday to Friday so the build gets two more days of testing…</div>
            </div>
          </div>

          <div class="panel" id="p-history" role="tabpanel" aria-labelledby="t-history" hidden={tab !== "history"}>
            <h3>History</h3>
            <p class="sub">Today, newest last. Open a row to see what was heard next to what was written.</p>
            <div class="rows">
              {#each BOARD as row, i (i)}
                <button type="button" class="row" aria-expanded={open === i} onclick={() => (open = i)}>
                  <span class="name">{row.app}</span>
                  <span class="meta">
                    <span class="when">{row.time}</span>
                    <span class="tag">{row.words.toLocaleString("en-US")} words</span>
                    <span class="tag" class:on={row.status === "Pasted"}>{row.status}</span>
                  </span>
                </button>
                {#if open === i}<div class="row-open"><Pair raw={row.raw} text={row.text} note /></div>{/if}
              {/each}
            </div>
          </div>

          <div class="panel" id="p-polish" role="tabpanel" aria-labelledby="t-polish" hidden={tab !== "polish"}>
            <h3>AI polish</h3>
            <p class="sub">Off until you add your own key. One call, text only, to the provider you pick.</p>
            <div class="rows">
              {#each PROVIDERS as [name, tag] (name)}
                <div class="row"><span class="ico">{name[0]}</span><span class="name">{name}</span><span class="meta"><span class="tag" class:on={tag === "On this Mac"}>{tag}</span></span></div>
              {/each}
            </div>
            <div class="sect">Try it</div>
            <Pair raw={sample.raw} text={sample.text} />
          </div>

          <div class="panel" id="p-lang" role="tabpanel" aria-labelledby="t-lang" hidden={tab !== "lang"}>
            <h3>Speech</h3>
            <p class="sub">Languages you speak. Put your main one first.</p>
            <div class="langs">
              <span class="lang on">English <small>main</small></span>
              <span class="lang on">Malayalam</span>
              {#each LANGS as l (l)}<span class="lang">{l}</span>{/each}
            </div>
            <div class="callout">Whisper writes in whichever language it detects, so a strong accent can turn English into Malay. With your languages ticked, Hams only chooses between those.</div>
            <div class="sect">Engine</div>
            <div class="rows">
              <div class="row"><span class="name">Speech model</span><span class="meta"><span class="tag on">On this Mac</span></span></div>
              <div class="row"><span class="name">Write while I speak</span><span class="meta"><span class="tag">Automatic</span></span></div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</section>
