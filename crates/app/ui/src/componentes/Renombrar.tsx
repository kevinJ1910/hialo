// Renombrado masivo: plantilla con marcadores, buscar y reemplazar (texto o expresión regular),
// mayúsculas y contador. La vista previa la calcula Rust y al aplicar se puede deshacer con Ctrl+Z.
import { createEffect, createSignal, For, on, Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { api } from '../api';
import { refrescarHistorial } from '../historial';
import { bus } from '../estado';
import type { PatronRenombrado, PropuestaNombre } from '../tipos';
import { aviso } from '../ui';
import { padreDe } from '../util';
import { abrirModal, Dialogo } from './Dialogo';

const MARCADORES: [string, string][] = [
  ['{nombre}', 'nombre actual'],
  ['{n}', 'contador'],
  ['{fecha}', 'fecha de modificación'],
  ['{padre}', 'carpeta'],
  ['{ext}', 'extensión'],
];

function Renombrar(props: { rutas: string[]; cerrar: () => void }) {
  const [p, setP] = createStore<PatronRenombrado>({
    plantilla: '{nombre}',
    buscar: '',
    reemplazar: '',
    regex: false,
    distinguir_mayusculas: false,
    caso: 'igual',
    inicio: 1,
    paso: 1,
    digitos: 2,
  });
  const [propuestas, setPropuestas] = createSignal<PropuestaNombre[]>([]);
  const [error, setError] = createSignal('');
  const [aplicando, setAplicando] = createSignal(false);
  let plantilla!: HTMLInputElement;

  // Vista previa con un pequeño retraso mientras se escribe.
  let t: number | undefined, pedido = 0;
  createEffect(
    on(
      () => JSON.stringify(p),
      () => {
        clearTimeout(t);
        t = window.setTimeout(async () => {
          const n = ++pedido;
          try {
            const v = await api.proponerRenombrado(props.rutas, { ...p });
            if (n === pedido) (setPropuestas(v), setError(''));
          } catch (e) {
            if (n === pedido) setError(String(e));
          }
        }, 120);
      },
    ),
  );

  const cambios = () => propuestas().filter((x) => x.nuevo !== x.actual).length;
  const conError = () => propuestas().filter((x) => x.error).length;

  const insertar = (m: string) => {
    const i = plantilla.selectionStart ?? p.plantilla.length;
    setP('plantilla', p.plantilla.slice(0, i) + m + p.plantilla.slice(plantilla.selectionEnd ?? i));
    plantilla.focus();
  };

  const aplicar = async () => {
    setAplicando(true);
    try {
      const n = await api.aplicarRenombrado(props.rutas, { ...p });
      aviso(`${n} elemento${n === 1 ? '' : 's'} renombrado${n === 1 ? '' : 's'} · Ctrl+Z para deshacer`);
      bus.emit('cambios', [...new Set(props.rutas.map(padreDe))]);
      void refrescarHistorial();
      props.cerrar();
    } catch (e) {
      setError(String(e));
    } finally {
      setAplicando(false);
    }
  };

  return (
    <Dialogo
      titulo={`Renombrar ${props.rutas.length} elementos`}
      ancho={860}
      alCerrar={props.cerrar}
      pie={
        <>
          <span class="pie-info">
            {cambios()} cambio{cambios() === 1 ? '' : 's'}
            <Show when={conError()}> · <b class="mal">{conError()} con problemas</b></Show>
          </span>
          <button class="sec" onClick={props.cerrar}>
            Cancelar
          </button>
          <button disabled={!cambios() || !!conError() || !!error() || aplicando()} onClick={() => void aplicar()}>
            Renombrar
          </button>
        </>
      }
    >
      <div class="form-rejilla">
        <label>Nuevo nombre</label>
        <div>
          <input ref={plantilla} value={p.plantilla} spellcheck={false} onInput={(e) => setP('plantilla', e.currentTarget.value)} />
          <div class="chips-marcadores">
            <For each={MARCADORES}>
              {([m, d]) => (
                <button class="chip-m" title={d} onClick={() => insertar(m)}>
                  {m}
                </button>
              )}
            </For>
          </div>
        </div>
        <label>Buscar</label>
        <div class="fila-campos">
          <input value={p.buscar} placeholder="texto a cambiar" spellcheck={false} onInput={(e) => setP('buscar', e.currentTarget.value)} />
          <input value={p.reemplazar} placeholder="reemplazar por" spellcheck={false} onInput={(e) => setP('reemplazar', e.currentTarget.value)} />
        </div>
        <span />
        <div class="fila-campos">
          <label class="casilla-l">
            <input type="checkbox" checked={p.regex} onChange={(e) => setP('regex', e.currentTarget.checked)} /> Expresión regular
          </label>
          <label class="casilla-l">
            <input type="checkbox" checked={p.distinguir_mayusculas} onChange={(e) => setP('distinguir_mayusculas', e.currentTarget.checked)} /> Distinguir mayúsculas
          </label>
        </div>
        <label>Mayúsculas</label>
        <div class="seg">
          <For each={[['igual', 'Sin cambios'], ['minusculas', 'minúsculas'], ['mayusculas', 'MAYÚSCULAS'], ['titulo', 'Tipo Título']] as const}>
            {([v, t]) => (
              <button classList={{ on: p.caso === v }} onClick={() => setP('caso', v)}>
                {t}
              </button>
            )}
          </For>
        </div>
        <label>Contador</label>
        <div class="fila-campos numeros">
          <span>desde</span>
          <input type="number" min="0" value={p.inicio} onInput={(e) => setP('inicio', Math.max(0, Number(e.currentTarget.value) || 0))} />
          <span>de</span>
          <input type="number" min="1" value={p.paso} onInput={(e) => setP('paso', Math.max(1, Number(e.currentTarget.value) || 1))} />
          <span>en</span>
          <input type="number" min="1" max="12" value={p.digitos} onInput={(e) => setP('digitos', Math.min(12, Math.max(1, Number(e.currentTarget.value) || 1)))} />
          <span>dígitos</span>
        </div>
      </div>
      <Show when={error()}>
        <div class="aviso-error">{error()}</div>
      </Show>
      <div class="tabla-previa">
        <For each={propuestas()}>
          {(x) => (
            <div class="fila-previa" classList={{ igual: x.nuevo === x.actual, mal: !!x.error }} title={x.error ?? ''}>
              <span class="antes">{x.actual}</span>
              <span class="flecha">→</span>
              <span class="despues">{x.nuevo}</span>
              <Show when={x.error}>
                <small class="motivo">{x.error}</small>
              </Show>
            </div>
          )}
        </For>
      </div>
    </Dialogo>
  );
}

export function abrirRenombrado(rutas: string[]): void {
  abrirModal((cerrar) => <Renombrar rutas={rutas} cerrar={cerrar} />);
}
