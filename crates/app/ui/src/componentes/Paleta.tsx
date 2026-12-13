// Paleta de comandos (Ctrl+K): acciones, lugares y archivos del índice en un solo cuadro.
import { createEffect, createSignal, For, on, onCleanup, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { api } from '../api';
import { estado } from '../estado';
import { lugares } from '../lateral';
import type { Hallazgo } from '../tipos';
import { icono, padreDe } from '../util';

export interface Accion {
  nombre: string;
  icono: string;
  atajo?: string;
  ejecutar: () => void;
}

type Item =
  | { tipo: 'accion'; a: Accion; marcas: number[] }
  | { tipo: 'lugar'; nombre: string; ruta: string; icono: string; marcas: number[] }
  | { tipo: 'archivo'; h: Hallazgo };

let acciones: () => Accion[] = () => [];
const [abierta, setAbierta] = createSignal(false);

/** Coincidencia difusa simple (subsecuencia) con puntuación: premia letras seguidas y al inicio de palabra. */
export function difuso(texto: string, q: string): { puntos: number; marcas: number[] } | null {
  if (!q) return { puntos: 0, marcas: [] };
  const t = [...texto.toLowerCase()], c = [...q.toLowerCase().replace(/\s+/g, '')];
  const marcas: number[] = [];
  let puntos = 0, j = 0, previo = -2;
  for (let i = 0; i < t.length && j < c.length; i++) {
    if (t[i] !== c[j]) continue;
    puntos += 1 + (i === previo + 1 ? 3 : 0) + (i === 0 || /[\s_\-./\\]/.test(t[i - 1]) ? 4 : 0);
    marcas.push(i);
    previo = i;
    j++;
  }
  return j === c.length ? { puntos: puntos - t.length * 0.01, marcas } : null;
}

function Marcado(p: { texto: string; marcas: number[] }) {
  const m = () => new Set(p.marcas);
  return <For each={[...p.texto]}>{(c, i) => (m().has(i()) ? <mark>{c}</mark> : c)}</For>;
}

function Paleta() {
  const [texto, setTexto] = createSignal('');
  const [archivos, setArchivos] = createSignal<Hallazgo[]>([]);
  const [sel, setSel] = createSignal(0);
  let entrada!: HTMLInputElement;
  let lista!: HTMLDivElement;

  // Archivos del índice: se piden con una pequeña espera para no lanzar una búsqueda por tecla.
  let espera: number | undefined;
  let pedido = 0;
  createEffect(
    on(texto, (q) => {
      clearTimeout(espera);
      if (q.trim().length < 2) return setArchivos([]);
      const n = ++pedido;
      espera = window.setTimeout(async () => {
        const r = await api.buscarIndice(q, 30).catch(() => []);
        if (n === pedido) setArchivos(r);
      }, 90);
    }),
  );

  const items = (): Item[] => {
    const q = texto().trim();
    const conPuntos = <T,>(v: T[], nombre: (x: T) => string) =>
      v
        .map((x) => ({ x, d: difuso(nombre(x), q) }))
        .filter((r) => r.d)
        .sort((a, b) => b.d!.puntos - a.d!.puntos);
    const vistos = new Set<string>();
    const sitios = conPuntos(lugares(), (l) => l.nombre)
      .filter(({ x }) => !vistos.has(x.ruta.toLowerCase()) && vistos.add(x.ruta.toLowerCase()))
      .slice(0, q ? 6 : 8)
      .map(({ x, d }) => ({ tipo: 'lugar' as const, ...x, marcas: d!.marcas }));
    const acc = conPuntos(acciones(), (a) => a.nombre)
      .slice(0, q ? 8 : 12)
      .map(({ x, d }) => ({ tipo: 'accion' as const, a: x, marcas: d!.marcas }));
    const arch = archivos().map((h) => ({ tipo: 'archivo' as const, h }));
    return q ? [...acc, ...sitios, ...arch] : [...acc, ...sitios];
  };

  createEffect(on(items, () => setSel(0)));

  const ejecutar = (it: Item | undefined, nuevaPestana = false) => {
    if (!it) return;
    setAbierta(false);
    const p = estado.activo;
    if (it.tipo === 'accion') return it.a.ejecutar();
    if (!p) return;
    if (it.tipo === 'lugar') return void (nuevaPestana ? p.nuevaPestana(it.ruta) : p.ir(it.ruta));
    // Archivo: abrir su carpeta y seleccionarlo; con Ctrl+Enter, abrirlo directamente.
    if (it.h.es_dir) return void (nuevaPestana ? p.nuevaPestana(it.h.ruta) : p.ir(it.h.ruta));
    if (nuevaPestana) return void api.abrir(it.h.ruta);
    void p.ir(padreDe(it.h.ruta)).then(() => p.seleccionarRuta(it.h.ruta));
  };

  const tecla = (e: KeyboardEvent) => {
    e.stopPropagation();
    const n = items().length;
    if (e.key === 'Escape') setAbierta(false);
    else if (e.key === 'ArrowDown') setSel((sel() + 1) % Math.max(n, 1));
    else if (e.key === 'ArrowUp') setSel((sel() - 1 + n) % Math.max(n, 1));
    else if (e.key === 'Enter') ejecutar(items()[sel()], e.ctrlKey || e.metaKey);
    else return;
    e.preventDefault();
    lista?.querySelector('.p-item.on')?.scrollIntoView({ block: 'nearest' });
  };

  onMount(() => entrada.focus());
  const fuera = (e: PointerEvent) => !(e.target as HTMLElement).closest('.paleta') && setAbierta(false);
  document.addEventListener('pointerdown', fuera, true);
  onCleanup(() => document.removeEventListener('pointerdown', fuera, true));

  const titulo = (it: Item, i: number) => {
    const prev = items()[i - 1];
    if (prev?.tipo === it.tipo) return null;
    return { accion: 'Acciones', lugar: 'Lugares', archivo: 'Archivos del índice' }[it.tipo];
  };

  return (
    <div class="paleta-fondo">
      <div class="paleta" onKeyDown={tecla}>
        <input ref={entrada} placeholder="Escribe una acción, un lugar o un archivo…" spellcheck={false} onInput={(e) => setTexto(e.currentTarget.value)} />
        <div class="p-lista" ref={lista}>
          <For each={items()}>
            {(it, i) => (
              <>
                <Show when={titulo(it, i())}>{(t) => <h6>{t()}</h6>}</Show>
                <div class="p-item" classList={{ on: sel() === i() }} onPointerMove={() => setSel(i())} onClick={(e) => ejecutar(it, e.ctrlKey)}>
                  {it.tipo === 'accion' ? (
                    <>
                      <span class="ic">{it.a.icono}</span>
                      <span class="p-t"><Marcado texto={it.a.nombre} marcas={it.marcas} /></span>
                      <kbd>{it.a.atajo ?? ''}</kbd>
                    </>
                  ) : it.tipo === 'lugar' ? (
                    <>
                      <span class="ic">{it.icono}</span>
                      <span class="p-t"><Marcado texto={it.nombre} marcas={it.marcas} /></span>
                      <small>{it.ruta}</small>
                    </>
                  ) : (
                    <>
                      <span class="ic">{it.h.es_dir ? '📁' : icono({ tipo: 'otro', extension: it.h.nombre.split('.').pop()?.toLowerCase() ?? '' })}</span>
                      <span class="p-t"><Marcado texto={it.h.nombre} marcas={it.h.posiciones} /></span>
                      <small>{it.h.carpeta}</small>
                    </>
                  )}
                </div>
              </>
            )}
          </For>
          <Show when={!items().length}>
            <div class="p-vacio">Sin resultados</div>
          </Show>
        </div>
        <div class="p-pie">↑↓ elegir · Enter abrir · Ctrl+Enter en pestaña nueva o abrir el archivo · Esc cerrar</div>
      </div>
    </div>
  );
}

export function iniciarPaleta(raiz: HTMLElement, listaAcciones: () => Accion[]): void {
  acciones = listaAcciones;
  render(() => <Show when={abierta()}><Paleta /></Show>, raiz);
}

export const abrirPaleta = (): void => {
  setAbierta(!abierta());
};
