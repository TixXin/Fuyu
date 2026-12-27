import type { Outbound, Surface, ViewFrame, WidgetContext } from './generated/api.js'

type Update = Extract<Outbound, { 'widget.update': unknown }>['widget.update']
type Fields = Required<WidgetContext>
export type WidgetSnapshot = Readonly<Omit<Fields, 'config'>> & { readonly config: Readonly<Fields['config']> }
export type WidgetFrame = Readonly<Omit<ViewFrame, 'widget'>> & { readonly widget?: WidgetSnapshot | null }
export type WidgetPatch = Record<string, boolean | number | string | null>

export interface WidgetControls {
  redraw(surface?: Surface): void
  onlyRowsChanged(surface: Surface, list: string): void
  updateWidget(instance: Update['instance'], expectedRevision: Update['expected_revision'], patch: WidgetPatch): void
}
