import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import ReportTable from './ReportTable.svelte';
import type { NoteRow } from '../drum-map';
import type { Choice, OverrideChoice } from '../overrides';

function row(overrides: Partial<NoteRow>): NoteRow {
  return {
    source_note: 36,
    source_name: 'Kick',
    hit_count: 1,
    target_note: 24,
    target_name: 'Kick',
    lossy: false,
    unmapped: false,
    ...overrides,
  };
}

describe('ReportTable', () => {
  it('renders one row per used note with names, hits and targets', () => {
    render(ReportTable, {
      rows: [row({}), row({ source_note: 38, source_name: 'Snare', target_note: 26 })],
      overrides: new Map(),
      targetNotes: [],
    });
    expect(screen.getAllByTestId('report-row')).toHaveLength(2);
    expect(screen.getByText('Kick')).toBeInTheDocument();
    expect(screen.getByText('24 Kick')).toBeInTheDocument();
  });

  it('marks fallback conversions with a LOSSY badge', () => {
    render(ReportTable, {
      rows: [row({ lossy: true }), row({ source_note: 38, source_name: 'Snare' })],
      overrides: new Map(),
      targetNotes: [],
    });
    expect(screen.getByTestId('lossy-badge')).toBeInTheDocument();
    expect(screen.getAllByTestId('exact-badge')).toHaveLength(1);
  });

  it('offers keep/drop/reassign overrides for unmapped notes (ADR-004)', async () => {
    const onOverride = vi.fn<(note: number, choice: Choice) => void>();
    render(ReportTable, {
      rows: [row({ unmapped: true, target_note: null, target_name: null })],
      overrides: new Map(),
      targetNotes: [
        { note: 24, name: 'Kick' },
        { note: 26, name: 'Snare' },
      ],
      onOverride,
    });
    const select = screen.getByRole('combobox', { name: /override for note 36/i });
    expect(screen.getByTestId('unmapped-badge')).toBeInTheDocument();
    await fireEvent.change(select, { target: { value: 'drop' } });
    expect(onOverride).toHaveBeenCalledWith(36, { kind: 'drop' });
    await fireEvent.change(select, { target: { value: 'reassign:26' } });
    expect(onOverride).toHaveBeenCalledWith(36, { kind: 'reassign', note: 26 });
    // Unmapped notes are kept by default: "keep as-is" is that choice, listed once.
    expect(screen.getAllByRole('option', { name: 'keep as-is' })).toHaveLength(1);
    await fireEvent.change(select, { target: { value: 'default' } });
    expect(onOverride).toHaveBeenCalledWith(36, { kind: 'default' });
  });

  it('shows the effective override for an unmapped note', () => {
    render(ReportTable, {
      rows: [row({ unmapped: true, target_note: null, target_name: null })],
      overrides: new Map<number, OverrideChoice>([[36, { kind: 'reassign', note: 26 }]]),
      targetNotes: [],
    });
    expect(screen.getByText(/→ 26/)).toBeInTheDocument();
  });

  it('gives mapped notes no override dropdown', () => {
    render(ReportTable, {
      rows: [row({})],
      overrides: new Map(),
      targetNotes: [],
    });
    expect(screen.queryByRole('combobox')).not.toBeInTheDocument();
  });

  it('offers keep/drop/reassign overrides for LOSSY notes too (SPEC §4.3)', async () => {
    const onOverride = vi.fn<(note: number, choice: Choice) => void>();
    render(ReportTable, {
      rows: [row({ lossy: true, target_note: 46, target_name: 'Open HH' })],
      overrides: new Map(),
      targetNotes: [
        { note: 24, name: 'Kick' },
        { note: 26, name: 'Snare' },
      ],
      onOverride,
    });
    // Lossy rows get the same override dropdown as unmapped ones.
    const select = screen.getByRole('combobox', { name: /override for note 36/i });
    expect(screen.getByTestId('lossy-badge')).toBeInTheDocument();
    await fireEvent.change(select, { target: { value: 'reassign:26' } });
    expect(onOverride).toHaveBeenCalledWith(36, { kind: 'reassign', note: 26 });
    await fireEvent.change(select, { target: { value: 'drop' } });
    expect(onOverride).toHaveBeenCalledWith(36, { kind: 'drop' });
  });

  it('shows the effective override on a lossy row', () => {
    render(ReportTable, {
      rows: [row({ lossy: true, target_note: 46, target_name: 'Open HH' })],
      overrides: new Map<number, OverrideChoice>([[36, { kind: 'reassign', note: 26 }]]),
      targetNotes: [{ note: 26, name: 'Snare' }],
    });
    expect(screen.getByText('→ 26 Snare')).toBeInTheDocument();
  });

  it('shows kept-as-is for a lossy row with an explicit keep override', () => {
    render(ReportTable, {
      rows: [row({ lossy: true, target_note: 46, target_name: 'Open HH' })],
      overrides: new Map<number, OverrideChoice>([[36, { kind: 'keep' }]]),
      targetNotes: [],
    });
    expect(screen.getByText('kept as-is')).toBeInTheDocument();
  });

  it('shows the mapped target as the default choice of a LOSSY row', async () => {
    const onOverride = vi.fn<(note: number, choice: Choice) => void>();
    render(ReportTable, {
      rows: [row({ lossy: true, target_note: 46, target_name: 'Open HH' })],
      overrides: new Map(),
      targetNotes: [],
      onOverride,
    });
    const select = screen.getByRole('combobox') as HTMLSelectElement;
    expect(select.selectedOptions[0]).toHaveTextContent('46 Open HH (default)');
    await fireEvent.change(select, { target: { value: 'keep' } });
    expect(onOverride).toHaveBeenCalledWith(36, { kind: 'keep' });
  });

  it('still names the mapped target when a LOSSY row is overridden', () => {
    render(ReportTable, {
      rows: [row({ lossy: true, target_note: null, target_name: null })],
      defaultRows: [row({ lossy: true, target_note: 46, target_name: 'Open HH' })],
      overrides: new Map<number, OverrideChoice>([[36, { kind: 'keep' }]]),
      targetNotes: [],
    });
    const select = screen.getByRole('combobox') as HTMLSelectElement;
    expect(select.selectedOptions[0]).toHaveTextContent('keep as-is');
    expect(screen.getByRole('option', { name: '46 Open HH (default)' })).toBeInTheDocument();
  });

  it('lets an override on an exact row be undone', () => {
    render(ReportTable, {
      rows: [row({ target_note: null, target_name: null })],
      overrides: new Map<number, OverrideChoice>([[36, { kind: 'drop' }]]),
      targetNotes: [],
    });
    expect(screen.getByRole('combobox')).toHaveValue('drop');
  });
});
