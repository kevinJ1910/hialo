// Burbujas de operaciones en segundo plano (copiar, mover, eliminar) con progreso, pausa y cancelación.
// Primer componente en SolidJS: la reactividad fina actualiza solo la barra que cambia.
import { createSignal, For, Show } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import { render } from 'solid-js/web';
import { api, escuchar } from '../api';
import { bus } from '../estado';
import type { EstadoTarea } from '../tipos';
import { aviso } from '../ui';
import { fmtTam as formatoTamano } from '../util';

const VERBO = { copiar: 'Copiando', mover: 'Moviendo', eliminar: 'Enviando a la papelera', comprimir: 'Comprimiendo', extraer: 'Extrayendo' } as const;
const HECHO = { copiar: 'copiado', mover: 'movido', eliminar: 'enviado a la papelera', comprimir: 'comprimido', extraer: 'extraído' } as const;
/** Tiempo que una tarea terminada sigue visible. */
const RETENER_MS = 2500;

const [tareas, setTareas] = createStore<EstadoTarea[]>([]);
const [abierto, setAbierto] = createSignal(true);

const elementos = (n: number) => (n === 1 ? '1 elemento' : `${n} elementos`);
const pct = (t: EstadoTarea) => (t.avance.total ? Math.min(100, (t.avance.hechos / t.avance.total) * 100) : t.fase === 'terminada' ? 100 : 0);

function alCambiar(t: EstadoTarea): void {
  setTareas(
    produce((v) => {
      const i = v.findIndex((x) => x.id === t.id);
      if (i >= 0) v[i] = t;
      else v.unshift(t);
    }),
  );
  if (t.fase === 'en_curso' || t.fase === 'pausada') return;
  if (t.carpetas.length) bus.emit('cambios', t.carpetas);
  bus.emit('historial', null);
  if (t.fase === 'terminada') {
    const plural = t.elementos === 1 ? '' : 's';
    const texto = t.tipo === 'extraer' ? 'Archivo extraído' : `${elementos(t.elementos)} ${HECHO[t.tipo]}${t.tipo === 'eliminar' ? '' : plural}`;
    aviso(`${texto} · Ctrl+Z para deshacer`);
  } else if (t.fase === 'fallida') aviso(t.error ?? 'La operación falló', true);
  else aviso('Operación cancelada');
  setTimeout(() => setTareas((v) => v.filter((x) => x.id !== t.id)), RETENER_MS);
}

function Burbuja(p: { t: EstadoTarea }) {
  const activa = () => p.t.fase === 'en_curso' || p.t.fase === 'pausada';
  return (
    <div class="tarea" classList={{ pausada: p.t.fase === 'pausada', fallida: p.t.fase === 'fallida', hecha: p.t.fase === 'terminada' }}>
      <div class="tarea-cab">
        <span class="tarea-titulo">
          {activa() ? VERBO[p.t.tipo] : p.t.fase === 'terminada' ? 'Listo' : p.t.fase === 'cancelada' ? 'Cancelado' : 'Error'} · {elementos(p.t.elementos)}
        </span>
        <Show when={activa()}>
          <button
            class="tarea-b"
            title={p.t.fase === 'pausada' ? 'Reanudar' : 'Pausar'}
            onClick={() => void (p.t.fase === 'pausada' ? api.reanudarTarea(p.t.id) : api.pausarTarea(p.t.id))}
          >
            {p.t.fase === 'pausada' ? '▶' : '❚❚'}
          </button>
          <button class="tarea-b" title="Cancelar" onClick={() => void api.cancelarTarea(p.t.id)}>
            ✕
          </button>
        </Show>
      </div>
      <div class="tarea-barra">
        <div style={{ width: `${pct(p.t)}%` }} />
      </div>
      <Show when={p.t.avance.total > 0}>
        <small>
          {formatoTamano(p.t.avance.hechos)} de {formatoTamano(p.t.avance.total)}
          {p.t.fase === 'pausada' ? ' · en pausa' : ''}
        </small>
      </Show>
    </div>
  );
}

function Tareas() {
  return (
    <Show when={tareas.length}>
      <div class="tareas">
        <button class="tareas-cab" onClick={() => setAbierto(!abierto())}>
          {tareas.filter((t) => t.fase === 'en_curso' || t.fase === 'pausada').length || '✓'} en curso
          <span>{abierto() ? '▾' : '▴'}</span>
        </button>
        <Show when={abierto()}>
          <For each={tareas}>{(t) => <Burbuja t={t} />}</For>
        </Show>
      </div>
    </Show>
  );
}

export function iniciarTareas(raiz: HTMLElement): void {
  escuchar('tarea', alCambiar);
  render(() => <Tareas />, raiz);
}
