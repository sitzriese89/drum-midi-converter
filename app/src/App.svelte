<script lang="ts">
  import { untrack } from 'svelte';

  // The conversion flow (SPEC §4): file in, source/target dropdowns with detection hint and
  // mismatch warning, convert, table-first report with overrides, save + drag-out (Q13).
  // The map editor (SPEC §3.4, Q6) lives behind the "Map editor" tab.
  import { listMaps, version } from './lib/drum-map';
  import { Converter } from './lib/converter.svelte';
  import { isTauri, readMidiFile } from './lib/files';
  import { UserMaps } from './lib/user-maps.svelte';
  import { MapEditor } from './lib/map-editor.svelte';
  import ReportTable from './lib/components/ReportTable.svelte';
  import MapEditorView from './lib/components/MapEditor.svelte';

  const userMaps = new UserMaps();
  const editor = new MapEditor(userMaps);
  const converter = new Converter();

  let view = $state<'convert' | 'maps'>('convert');

  // The converter's catalog is the built-ins plus the user maps; every change to the stored
  // maps (load, save, delete) reloads it, so the next conversion uses the current maps.
  void editor.load(listMaps());
  $effect(() => {
    if (userMaps.revision < 0) return;
    const tomls = userMaps.tomls;
    // Only the stored maps may re-run this, not the picks and results loadCatalog reads.
    untrack(() => converter.loadCatalog(tomls));
  });

  // Desktop: native dialogs and drag-out (Tauri commands). Web (M4): a file input in,
  // a browser download out — a browser can't hand a DAW a real file, so no drag-out.
  const desktop = isTauri();
  let fileInput = $state<HTMLInputElement>();

  let draggingOver = $state(false);
  // Back to empty with every new output: an older temp file must not be dragged again.
  let dragUrl = $derived.by(() => {
    void converter.converted;
    return '';
  });
  // Named after the target the output was converted to.
  const outputName = $derived.by(() => {
    const base = converter.file?.name.replace(/\.midi?$/i, '') ?? 'converted';
    return `${base} (${converter.convertedTo}).mid`.replace(/[/\\:*?"<>|]/g, '-');
  });

  const hintMapName = $derived(
    converter.maps.find((m) => m.id === converter.hint?.map_id)?.name ??
      converter.hint?.map_id ??
      '',
  );
  // Only shown with the mismatch warning, which needs a known coverage.
  const coveragePercent = $derived(Math.round((converter.coverage ?? 0) * 100));

  async function onDrop(event: DragEvent) {
    event.preventDefault();
    draggingOver = false;
    const file = event.dataTransfer?.files[0];
    if (file) converter.loadFile(await readMidiFile(file));
  }

  function onDragOver(event: DragEvent) {
    event.preventDefault();
    draggingOver = true;
  }

  async function onDragOut(event: DragEvent) {
    if (!converter.converted) return;
    dragUrl = (await converter.dragOut(outputName)) ?? '';
    event.dataTransfer?.setData('DownloadURL', `audio/midi:${outputName}:${dragUrl}`);
    event.dataTransfer?.setData('text/uri-list', dragUrl);
  }

  async function onSave() {
    await converter.save(outputName);
  }
</script>

<main>
  <h1>Drum MIDI Converter</h1>

  <nav class="views">
    <button
      class:active={view === 'convert'}
      onclick={() => (view = 'convert')}
      data-testid="view-convert"
    >
      Converter
    </button>
    <button class:active={view === 'maps'} onclick={() => (view = 'maps')} data-testid="view-maps">
      Map editor
    </button>
  </nav>

  {#if view === 'convert'}
    <section
      class="dropzone"
      class:active={draggingOver}
      aria-label="MIDI file drop zone"
      ondragover={onDragOver}
      ondragleave={() => (draggingOver = false)}
      ondrop={onDrop}
    >
      <p>
        <button
          data-testid="pick-file"
          onclick={() => (desktop ? converter.pickFile() : fileInput?.click())}
        >
          Choose MIDI file…
        </button>
        <input
          bind:this={fileInput}
          class="visually-hidden"
          type="file"
          accept=".mid,.midi,audio/midi"
          aria-label="Choose MIDI file"
          onchange={async (e) => {
            const input = e.currentTarget;
            const file = input.files?.[0];
            if (file) converter.loadFile(await readMidiFile(file));
            // Let the same file be picked again after a change.
            input.value = '';
          }}
        />
        or drag a .mid file here
      </p>
      {#if converter.file}
        <p>Loaded: <strong>{converter.file.name}</strong></p>
      {/if}
    </section>

    {#if converter.hint}
      <p class="hint-chip" data-testid="hint-chip">
        Looks like {hintMapName}
        <button onclick={() => converter.setFromId(converter.hint!.map_id)}>Use as source</button>
      </p>
    {/if}

    <section class="picks">
      <label>
        Source map
        <select
          value={converter.fromId}
          onchange={(e) => converter.setFromId(e.currentTarget.value)}
        >
          {#each converter.maps as map (map.id)}
            <option value={map.id}>{map.name}</option>
          {/each}
        </select>
      </label>
      <label>
        Target map
        <select value={converter.toId} onchange={(e) => converter.setToId(e.currentTarget.value)}>
          {#each converter.maps as map (map.id)}
            <option value={map.id}>{map.name}</option>
          {/each}
        </select>
      </label>
      <button onclick={() => converter.convert()}>Convert</button>
    </section>

    {#if converter.mismatch}
      <p class="warning" role="alert" data-testid="mismatch-warning">
        Not every used note is in the chosen source map ({coveragePercent}% covered). Unmapped notes
        are kept unless you override them.
      </p>
    {:else if converter.coverageUnknown}
      <p class="status" data-testid="coverage-unknown">
        How well the source map fits this file is unknown: no drum notes to check.
      </p>
    {/if}

    {#if converter.error}
      <p class="error" role="alert">{converter.error}</p>
    {/if}

    {#if converter.notice}
      <p class="status" role="status" data-testid="overrides-notice">{converter.notice}</p>
    {/if}

    {#if converter.report}
      <section class="report">
        <h2>Report</h2>
        <ReportTable
          rows={converter.report.rows}
          defaultRows={converter.defaultRows}
          overrides={converter.overrides}
          targetNotes={converter.targetNotes}
          onOverride={(note, choice) => converter.setOverride(note, choice)}
        />
        <div class="output">
          <button onclick={onSave} data-testid="save">
            {desktop ? 'Save converted file…' : 'Download converted file'}
          </button>
          {#if desktop && converter.converted}
            <a href={dragUrl} draggable="true" data-testid="drag-out" ondragstart={onDragOut}>
              Drag me into your DAW
            </a>
          {/if}
        </div>
      </section>
    {/if}
  {:else}
    <MapEditorView {editor} />
  {/if}

  <footer>drum-map core v{version()}</footer>
</main>
