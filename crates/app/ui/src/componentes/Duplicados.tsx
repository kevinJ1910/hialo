// Buscador de duplicados: tamaño → hash parcial → BLAKE3 completo, en Rust. Aquí se revisa qué
// copia conservar en cada grupo antes de enviar el resto a la papelera (se puede deshacer).
import { createMemo, createSignal, For, Show } from 'solid-js';
import { createStore, produce } from 'solid-js/store';
import { api } from '../api';
import { estado } from '../estado';
import type { AvanceDuplicados, GrupoDuplicados } from '../tipos';
import { aviso } from '../ui';
import { fmtFecha, fmtTam, nombreDe, padreDe } from '../util';
import { abrirModal, Dialogo } from './Dialogo';

const FASES = ['Buscando archivos', 'Comparando el principio de cada archivo', 'Comparando el contenido completo'];
const MINIMOS: [number, string][] = [
  [1, 'Todos'],
  [100 * 1024, '100 KB'],
  [1024 ** 2, '1 MB'],
  [10 * 1024 ** 2, '10 MB'],
  [100 * 1024 ** 2, '100 MB'],
];

interface Revision {
  grupo: GrupoDuplicados;
  conservar: string;
  borrar: Set<string>;
}

function Duplicados(props: { raiz: string; cerrar: () => void }) {
  const [minimo, setMinimo] = createSignal(1024 ** 2);
  const [avance, setAvance] = createSignal<AvanceDuplicados | null>(null);
  const [revision, setRevision] = createStore<Revision[]>([]);
  const [buscado, setBuscado] = createSignal(false);
  const [error, setError] = createSignal('');
  const [enviando, setEnviando] = createSignal(false);

  const buscar = async () => {
    setError('');
    setAvance({ fase: 0, hechos: 0, total: 0 });
    try {
      const g = await api.buscarDuplicados([props.raiz], minimo(), setAvance);
      if (g) {
        setRevision(g.map((grupo) => elegir(grupo, 'antigua')));
        setBuscado(true);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setAvance(null);
    }
  };

  /** Por defecto se conserva la copia más antigua (suele ser el original) y se marcan las demás. */
  const elegir = (grupo: GrupoDuplicados, criterio: 'antigua' | 'reciente' | 'corta'): Revision => {
    const orden = [...grupo.copias].sort((a, b) =>
      criterio === 'antigua' ? a.modificado - b.modificado : criterio === 'reciente' ? b.modificado - a.modificado : a.ruta.length - b.ruta.length,
    );
    const conservar = orden[0].ruta;
    return { grupo, conservar, borrar: new Set(grupo.copias.map((c) => c.ruta).filter((r) => r !== conservar)) };
  };

  const recuperable = createMemo(() => revision.reduce((s, r) => s + r.grupo.tamano * r.borrar.size, 0));
  const total = createMemo(() => revision.reduce((s, r) => s + r.borrar.size, 0));

  const enviar = async () => {
    setEnviando(true);
    let n = 0;
    try {
      for (const r of revision) {
        if (!r.borrar.size) continue;
        await api.eliminarDuplicados(r.conservar, [...r.borrar]);
        n += r.borrar.size;
      }
      aviso(`${n} copia${n === 1 ? '' : 's'} enviada${n === 1 ? '' : 's'} a la papelera · Ctrl+Z para deshacer`);
      props.cerrar();
    } catch (e) {
      setError(`${String(e)}${n ? ` (ya se enviaron ${n})` : ''}`);
    } finally {
      setEnviando(false);
    }
  };

  return (
    <Dialogo
      titulo="Buscar duplicados"
      ancho={920}
      alCerrar={() => (avance() && void api.cancelarDuplicados(), props.cerrar())}
      pie={
        <Show when={buscado() && revision.length}>
          <span class="pie-info">
            {total()} copia{total() === 1 ? '' : 's'} marcada{total() === 1 ? '' : 's'} · se recuperan <b>{fmtTam(recuperable())}</b>
          </span>
          <button class="sec" onClick={props.cerrar}>
            Cancelar
          </button>
          <button class="peligro-b" disabled={!total() || enviando()} onClick={() => void enviar()}>
            Enviar a la papelera
          </button>
        </Show>
      }
    >
      <div class="fila-campos">
        <span class="ruta-txt" title={props.raiz}>
          📁 {props.raiz}
        </span>
        <label>Tamaño mínimo</label>
        <select value={minimo()} onChange={(e) => setMinimo(Number(e.currentTarget.value))}>
          <For each={MINIMOS}>{([v, t]) => <option value={v}>{t}</option>}</For>
        </select>
        <button disabled={!!avance()} onClick={() => void buscar()}>
          {buscado() ? 'Volver a buscar' : 'Buscar'}
        </button>
      </div>
      <Show when={avance()}>
        {(a) => (
          <div class="progreso-caja">
            <div class="giro" />
            <div>
              <b>{FASES[a().fase] ?? ''}…</b>
              <div class="mapa-barra">
                <i style={{ width: a().total ? `${(a().hechos / a().total) * 100}%` : '30%' }} />
              </div>
              <small>{a().total ? `${a().hechos.toLocaleString('es')} de ${a().total.toLocaleString('es')}` : `${a().hechos.toLocaleString('es')} archivos`}</small>
            </div>
            <button class="sec" onClick={() => void api.cancelarDuplicados()}>
              Cancelar
            </button>
          </div>
        )}
      </Show>
      <Show when={error()}>
        <div class="aviso-error">{error()}</div>
      </Show>
      <Show when={buscado() && !avance()}>
        <Show when={revision.length} fallback={<div class="vacio-p">No hay archivos duplicados 🎉</div>}>
          <div class="fila-campos acciones-masa">
            <span>Conservar en cada grupo:</span>
            <button class="sec" onClick={() => setRevision(revision.map((r) => elegir(r.grupo, 'antigua')))}>
              la más antigua
            </button>
            <button class="sec" onClick={() => setRevision(revision.map((r) => elegir(r.grupo, 'reciente')))}>
              la más reciente
            </button>
            <button class="sec" onClick={() => setRevision(revision.map((r) => elegir(r.grupo, 'corta')))}>
              la de ruta más corta
            </button>
          </div>
          <div class="grupos-dup">
            <For each={revision}>
              {(r, gi) => (
                <div class="grupo-dup">
                  <div class="grupo-dup-cab">
                    <b>{nombreDe(r.grupo.copias[0].ruta)}</b>
                    <span>
                      {r.grupo.copias.length} copias · {fmtTam(r.grupo.tamano)} cada una
                    </span>
                  </div>
                  <For each={r.grupo.copias}>
                    {(c) => {
                      const conservada = () => r.conservar === c.ruta;
                      return (
                        <div class="copia" classList={{ conservada: conservada(), borrar: r.borrar.has(c.ruta) }}>
                          <label class="casilla-l" title="Enviar esta copia a la papelera">
                            <input
                              type="checkbox"
                              disabled={conservada()}
                              checked={r.borrar.has(c.ruta)}
                              onChange={(e) =>
                                setRevision(
                                  gi(),
                                  produce((x) => {
                                    const s = new Set(x.borrar);
                                    if (e.currentTarget.checked) s.add(c.ruta);
                                    else s.delete(c.ruta);
                                    x.borrar = s;
                                  }),
                                )
                              }
                            />
                          </label>
                          <span class="copia-ruta" title={c.ruta}>
                            {nombreDe(c.ruta)} <small>{padreDe(c.ruta)}</small>
                          </span>
                          <span class="copia-fecha">{fmtFecha(c.modificado)}</span>
                          <Show
                            when={!conservada()}
                            fallback={<span class="conserva">Se conserva</span>}
                          >
                            <button
                              class="enlace"
                              onClick={() =>
                                setRevision(
                                  gi(),
                                  produce((x) => {
                                    x.conservar = c.ruta;
                                    x.borrar = new Set(r.grupo.copias.map((k) => k.ruta).filter((k) => k !== c.ruta));
                                  }),
                                )
                              }
                            >
                              Conservar esta
                            </button>
                          </Show>
                          <button class="enlace" title="Mostrar en Hialo" onClick={() => (props.cerrar(), void estado.activo?.ir(padreDe(c.ruta)).then(() => estado.activo?.seleccionarRuta(c.ruta)))}>
                            📂
                          </button>
                        </div>
                      );
                    }}
                  </For>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Show>
    </Dialogo>
  );
}

export function abrirDuplicados(raiz: string): void {
  abrirModal((cerrar) => <Duplicados raiz={raiz} cerrar={cerrar} />);
}
