// Vista rápida a pantalla completa (Espacio): imágenes, PDF, Markdown, código, audio y video.
// ← y → recorren los archivos de la carpeta; Espacio o Escape cierran.
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { api } from '../api';
import type { Panel } from '../panel';
import type { Entrada } from '../tipos';
import { fmtTam } from '../util';
import { Contenido } from './Contenido';

interface Estado {
  panel: Panel;
  items: Entrada[];
  i: number;
}

const [abierta, setAbierta] = createSignal<Estado | null>(null);
const [detalle, setDetalle] = createSignal('');

export const rapidaAbierta = (): boolean => !!abierta();

export function vistaRapida(panel: Panel, ruta: string): void {
  const items = panel.entradas.filter((e) => !e.es_dir);
  const i = items.findIndex((e) => e.ruta === ruta);
  if (i < 0) return;
  setDetalle('');
  setAbierta({ panel, items, i });
}

export function moverRapida(d: number): void {
  const a = abierta();
  if (!a || a.items.length < 2) return;
  const i = (a.i + d + a.items.length) % a.items.length;
  setDetalle('');
  setAbierta({ ...a, i });
  a.panel.seleccionar([a.items[i].ruta], a.items[i].ruta);
}

export function cerrarRapida(): void {
  setAbierta(null);
}

function VistaRapida() {
  const actual = () => {
    const a = abierta();
    return a ? a.items[a.i] : undefined;
  };
  return (
    <Show when={abierta()}>
      <div class="rapida" onClick={(ev) => ev.target === ev.currentTarget && cerrarRapida()}>
        <button class="rapida-nav" title="Anterior (←)" onClick={() => moverRapida(-1)}>
          ‹
        </button>
        {/* Solo el contenido se vuelve a crear al cambiar de archivo; el fondo no parpadea. */}
        <Show when={actual()} keyed>
          {(e) => (
            <figure class="rapida-fig">
              <Contenido entrada={e} grande alMedir={setDetalle} />
              <figcaption>
                <b>{e.nombre}</b>
                <span>{[fmtTam(e.tamano), detalle(), `${(abierta()?.i ?? 0) + 1} de ${abierta()?.items.length ?? 0}`].filter(Boolean).join(' · ')}</span>
                <button class="rapida-abrir" onClick={() => void api.abrir(e.ruta)} title="Abrir con la aplicación predeterminada">
                  Abrir
                </button>
              </figcaption>
            </figure>
          )}
        </Show>
        <button class="rapida-nav" title="Siguiente (→)" onClick={() => moverRapida(1)}>
          ›
        </button>
      </div>
    </Show>
  );
}

export function iniciarVistaRapida(destino: HTMLElement): void {
  render(() => <VistaRapida />, destino);
}
