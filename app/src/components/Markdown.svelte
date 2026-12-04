<script lang="ts">
  // An answer of the AI panel: the tree of `parseMarkdown`, drawn by Svelte
  // (no HTML from the model). Code blocks use the viewer's colors; a cited
  // `file:line` opens the viewer there (`open`, else under the project).
  import { highlightLines } from "../lib/codeHighlight";
  import { parseMarkdown, type Inline } from "../lib/markdown";
  import { openMatch } from "../lib/search.svelte";
  import { t } from "../lib/i18n.svelte";

  let { text, open = (file: string, line: number) => openMatch(file, line, 0) }: { text: string; open?: (file: string, line: number) => void } =
    $props();
  const blocks = $derived(parseMarkdown(text));
</script>

{#snippet inline(items: Inline[])}
  {#each items as i, k (k)}
    {#if i.t === "text"}{i.text}
    {:else if i.t === "code"}<code>{i.text}</code>
    {:else if i.t === "strong"}<strong>{@render inline(i.children)}</strong>
    {:else if i.t === "em"}<em>{@render inline(i.children)}</em>
    {:else}<button
        type="button"
        class="ref"
        class:code={i.code}
        title={t("explain.openRef", { file: i.file, line: i.line })}
        onclick={() => open(i.file, i.line)}>{i.text}</button
      >{/if}
  {/each}
{/snippet}

<div class="md">
  {#each blocks as b, n (n)}
    {#if b.t === "heading"}
      <svelte:element this={`h${b.level + 2}`}>{@render inline(b.children)}</svelte:element>
    {:else if b.t === "para"}
      <p>{@render inline(b.children)}</p>
    {:else if b.t === "quote"}
      <blockquote>{@render inline(b.children)}</blockquote>
    {:else if b.t === "list"}
      <svelte:element this={b.ordered ? "ol" : "ul"}>
        {#each b.items as item, k (k)}
          <li style:margin-left="{item.depth * 16}px">{@render inline(item.children)}</li>
        {/each}
      </svelte:element>
    {:else}
      {@const lines = highlightLines(b.text, b.lang)}
      <pre class="block"><code
          >{#each lines as line, l (l)}{#each line as run, r (r)}{#if run.cls}<span class={run.cls}>{run.text}</span>{:else}{run.text}{/if}{/each}{l < lines.length - 1 ? "\n" : ""}{/each}</code
        ></pre>
    {/if}
  {/each}
</div>

<style>
  .md {
    font-size: 13px;
    line-height: 1.55;
    overflow-wrap: anywhere;
  }
  .md > :first-child {
    margin-top: 0;
  }
  p,
  blockquote {
    margin: 0 0 8px;
  }
  h3,
  h4,
  h5,
  h6 {
    margin: 12px 0 4px;
    font-size: 13px;
    font-weight: 650;
  }
  h3 {
    font-size: 14px;
  }
  ul,
  ol {
    margin: 0 0 8px;
    padding-left: 20px;
  }
  li {
    margin: 2px 0;
  }
  blockquote {
    padding-left: 10px;
    border-left: 3px solid var(--border);
    color: var(--text-muted);
  }
  code {
    font-family: var(--font-mono);
    font-size: 12px;
    padding: 0 4px;
    border-radius: 4px;
    background: var(--bg-active);
  }
  pre.block {
    margin: 0 0 8px;
    padding: 8px 10px;
    overflow-x: auto;
    border-radius: 6px;
    background: var(--bg);
    border: 1px solid var(--border);
  }
  pre.block code {
    padding: 0;
    background: none;
    font-size: 12px;
    line-height: 1.5;
    white-space: pre;
  }
  .ref {
    all: unset;
    cursor: pointer;
    color: var(--accent);
    text-decoration: underline;
    text-decoration-style: dotted;
    text-underline-offset: 2px;
  }
  .ref.code {
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .ref:hover,
  .ref:focus-visible {
    text-decoration-style: solid;
  }
  /* The viewer's colors (lib/codemirror.ts), from the same tokens. */
  :global(.md .tok-keyword, .md .tok-modifier, .md .tok-operatorKeyword) {
    color: var(--cm-keyword);
  }
  :global(.md .tok-string, .md .tok-string2, .md .tok-character) {
    color: var(--cm-string);
  }
  :global(.md .tok-number, .md .tok-bool, .md .tok-null) {
    color: var(--cm-number);
  }
  :global(.md .tok-comment) {
    color: var(--cm-comment);
    font-style: italic;
  }
  :global(.md .tok-typeName, .md .tok-className, .md .tok-namespace) {
    color: var(--cm-type);
  }
  :global(.md .tok-function) {
    color: var(--cm-function);
  }
  :global(.md .tok-meta, .md .tok-processingInstruction) {
    color: var(--cm-meta);
  }
</style>
