// Reglas de organización: condiciones → acción, siempre con simulación antes de aplicar.
// Una regla solo se puede marcar como automática después de ver su simulación.
import { createSignal, For, Match, onMount, Show, Switch } from 'solid-js';
import { createStore, produce, reconcile } from 'solid-js/store';
import { api } from '../api';
import { org } from '../org';
import type { Condicion, PasoRegla, Regla } from '../tipos';
import { aviso } from '../ui';
import { fmtTam, nombreDe } from '../util';
import { abrirModal, Dialogo } from './Dialogo';

const MB = 1024 * 1024;
/** Copia plana (sin proxies del store) para enviarla a Rust o editarla aparte. */
const copia = <T,>(x: T): T => JSON.parse(JSON.stringify(x));
const TIPOS_COND: [Condicion['tipo'], string][] = [
  ['extension', 'Extensión es'],
  ['nombre_contiene', 'Nombre contiene'],
  ['tamano_mayor', 'Tamaño mayor que (MB)'],
  ['tamano_menor', 'Tamaño menor que (MB)'],
  ['mas_antiguo', 'Sin modificar hace más de (días)'],
];

function condicionNueva(tipo: Condicion['tipo']): Condicion {
  switch (tipo) {
    case 'extension':
      return { tipo, lista: [] };
    case 'nombre_contiene':
      return { tipo, texto: '' };
    case 'tamano_mayor':
    case 'tamano_menor':
      return { tipo, bytes: 10 * MB };
    case 'mas_antiguo':
      return { tipo, dias: 30 };
  }
}

const reglaNueva = (carpeta: string): Regla => ({
  id: `r-${Date.now().toString(36)}`,
  nombre: '',
  carpeta,
  condiciones: [{ tipo: 'extension', lista: ['pdf'] }],
  accion: { tipo: 'mover', destino: '' },
  automatica: false,
});

function Reglas(props: { carpeta: string; cerrar: () => void }) {
  const [guardadas, setGuardadas] = createSignal<Regla[]>([]);
  const [r, setR] = createStore<Regla>(reglaNueva(props.carpeta));
  const [pasos, setPasos] = createSignal<PasoRegla[] | null>(null);
  const [elegidas, setElegidas] = createSignal(new Set<string>());
  const [error, setError] = createSignal('');
  const etiquetas = () => [...org.marcas.values()];

  const cargar = async () => setGuardadas(await api.reglas().catch(() => []));
  onMount(() => void cargar());

  // Cualquier cambio invalida la simulación (y con ella el permiso para hacerla automática).
  const cambiar = (f: () => void) => {
    f();
    setPasos(null);
    setError('');
  };
  const editar = (x: Regla) => cambiar(() => setR(reconcile(copia(x))));

  const simular = async () => {
    setError('');
    try {
      const v = await api.simularRegla(copia({ ...r }));
      setPasos(v);
      setElegidas(new Set(v.filter((p) => !p.omitido).map((p) => p.ruta)));
    } catch (e) {
      setError(String(e));
    }
  };

  const guardar = async () => {
    try {
      await api.guardarRegla(copia({ ...r }));
      await cargar();
      aviso(`Regla «${r.nombre}» guardada`);
    } catch (e) {
      setError(String(e));
    }
  };

  const aplicar = async () => {
    try {
      const id = await api.aplicarRegla(copia({ ...r }), [...elegidas()]);
      aviso(id ? 'Regla en marcha · Ctrl+Z para deshacer' : 'Etiquetas aplicadas');
      setPasos(null);
    } catch (e) {
      setError(String(e));
    }
  };

  const borrar = async () => {
    await api.borrarRegla(r.id).catch((e) => setError(String(e)));
    await cargar();
    editar(reglaNueva(props.carpeta));
  };

  const valorCond = (c: Condicion, i: number) => (
    <Switch>
      <Match when={c.tipo === 'extension' && c}>
        {(x) => (
          <input
            placeholder="pdf, docx, jpg"
            value={x().lista.join(', ')}
            onInput={(e) => cambiar(() => setR('condiciones', i, { tipo: 'extension', lista: e.currentTarget.value.split(/[\s,;]+/).filter(Boolean) }))}
          />
        )}
      </Match>
      <Match when={c.tipo === 'nombre_contiene' && c}>
        {(x) => <input placeholder="factura" value={x().texto} onInput={(e) => cambiar(() => setR('condiciones', i, { tipo: 'nombre_contiene', texto: e.currentTarget.value }))} />}
      </Match>
      <Match when={(c.tipo === 'tamano_mayor' || c.tipo === 'tamano_menor') && c}>
        {(x) => (
          <input
            type="number"
            min="0"
            step="0.1"
            value={Math.round(((x() as { bytes: number }).bytes / MB) * 10) / 10}
            onInput={(e) => cambiar(() => setR('condiciones', i, { tipo: c.tipo as 'tamano_mayor', bytes: Math.round(Math.max(0, Number(e.currentTarget.value) || 0) * MB) }))}
          />
        )}
      </Match>
      <Match when={c.tipo === 'mas_antiguo' && c}>
        {(x) => (
          <input type="number" min="0" value={x().dias} onInput={(e) => cambiar(() => setR('condiciones', i, { tipo: 'mas_antiguo', dias: Math.max(0, Math.round(Number(e.currentTarget.value) || 0)) }))} />
        )}
      </Match>
    </Switch>
  );

  const destino = () => (r.accion.tipo === 'mover' || r.accion.tipo === 'copiar' ? r.accion.destino : '');

  return (
    <Dialogo titulo="Reglas de organización" ancho={980} alCerrar={props.cerrar}>
      <div class="reglas">
        <aside class="reglas-lista">
          <button class="sec ancho" onClick={() => editar(reglaNueva(props.carpeta))}>
            ＋ Nueva regla
          </button>
          <For each={guardadas()} fallback={<div class="pista">Aún no hay reglas guardadas</div>}>
            {(g) => (
              <button class="regla-item" classList={{ on: g.id === r.id }} onClick={() => editar(g)}>
                <b>{g.nombre}</b>
                <small>
                  {nombreDe(g.carpeta) || g.carpeta}
                  {g.automatica ? ' · automática' : ''}
                </small>
              </button>
            )}
          </For>
        </aside>
        <div class="regla-editor">
          <div class="form-rejilla">
            <label>Nombre</label>
            <input value={r.nombre} placeholder="PDF de Descargas a Documentos" onInput={(e) => cambiar(() => setR('nombre', e.currentTarget.value))} />
            <label>En la carpeta</label>
            <input value={r.carpeta} spellcheck={false} onInput={(e) => cambiar(() => setR('carpeta', e.currentTarget.value))} />
            <label>Si se cumple</label>
            <div class="condiciones">
              <For each={r.condiciones}>
                {(c, i) => (
                  <div class="fila-campos">
                    <select value={c.tipo} onChange={(e) => cambiar(() => setR('condiciones', i(), condicionNueva(e.currentTarget.value as Condicion['tipo'])))}>
                      <For each={TIPOS_COND}>{([v, t]) => <option value={v}>{t}</option>}</For>
                    </select>
                    {valorCond(c, i())}
                    <button class="icono" title="Quitar condición" onClick={() => cambiar(() => setR('condiciones', produce((v) => v.splice(i(), 1))))}>
                      ✕
                    </button>
                  </div>
                )}
              </For>
              <button class="enlace" onClick={() => cambiar(() => setR('condiciones', produce((v) => v.push(condicionNueva('nombre_contiene')))))}>
                ＋ Añadir condición (se tienen que cumplir todas)
              </button>
            </div>
            <label>Entonces</label>
            <div class="fila-campos">
              <select
                value={r.accion.tipo}
                onChange={(e) => {
                  const t = e.currentTarget.value;
                  cambiar(() =>
                    setR(
                      'accion',
                      reconcile(
                        t === 'papelera' ? { tipo: 'papelera' } : t === 'etiquetar' ? { tipo: 'etiquetar', marca: etiquetas()[0]?.id ?? 0 } : { tipo: t as 'mover', destino: destino() },
                      ),
                    ),
                  );
                }}
              >
                <option value="mover">Mover a</option>
                <option value="copiar">Copiar a</option>
                <option value="etiquetar">Etiquetar con</option>
                <option value="papelera">Enviar a la papelera</option>
              </select>
              <Show when={r.accion.tipo === 'mover' || r.accion.tipo === 'copiar'}>
                <input value={destino()} placeholder="Carpeta de destino (ruta completa)" spellcheck={false} onInput={(e) => cambiar(() => setR('accion', { tipo: r.accion.tipo as 'mover', destino: e.currentTarget.value }))} />
              </Show>
              <Show when={r.accion.tipo === 'etiquetar'}>
                <select value={r.accion.tipo === 'etiquetar' ? r.accion.marca : 0} onChange={(e) => cambiar(() => setR('accion', { tipo: 'etiquetar', marca: Number(e.currentTarget.value) }))}>
                  <For each={etiquetas()} fallback={<option value="0">Crea primero una etiqueta</option>}>
                    {(m) => <option value={m.id}>{m.nombre}</option>}
                  </For>
                </select>
              </Show>
            </div>
            <span />
            <label class="casilla-l" title={pasos() ? '' : 'Simula la regla primero'}>
              <input type="checkbox" disabled={!pasos() && !r.automatica} checked={r.automatica} onChange={(e) => setR('automatica', e.currentTarget.checked)} />
              Aplicar sola a los archivos nuevos de la carpeta {pasos() || r.automatica ? '' : '(simula primero)'}
            </label>
          </div>
          <Show when={error()}>
            <div class="aviso-error">{error()}</div>
          </Show>
          <div class="fila-campos botones-regla">
            <button class="sec" onClick={() => void simular()}>
              ▶ Simular
            </button>
            <button class="sec" disabled={!r.nombre.trim()} onClick={() => void guardar()}>
              Guardar
            </button>
            <Show when={guardadas().some((g) => g.id === r.id)}>
              <button class="sec peligro-t" onClick={() => void borrar()}>
                Borrar regla
              </button>
            </Show>
          </div>
          <Show when={pasos()}>
            {(v) => (
              <div class="simulacion">
                <div class="sim-cab">
                  <b>
                    Simulación: {v().length} archivo{v().length === 1 ? '' : 's'} cumple{v().length === 1 ? '' : 'n'} la regla
                  </b>
                  <button disabled={!elegidas().size} onClick={() => void aplicar()}>
                    Aplicar a {elegidas().size}
                  </button>
                </div>
                <div class="tabla-previa">
                  <For each={v()} fallback={<div class="vacio-p">Ningún archivo cumple la regla ahora mismo</div>}>
                    {(p) => (
                      <label class="fila-previa" classList={{ mal: !!p.omitido }}>
                        <input
                          type="checkbox"
                          disabled={!!p.omitido}
                          checked={elegidas().has(p.ruta)}
                          onChange={(e) => {
                            const s = new Set(elegidas());
                            if (e.currentTarget.checked) s.add(p.ruta);
                            else s.delete(p.ruta);
                            setElegidas(s);
                          }}
                        />
                        <span class="antes">{p.nombre}</span>
                        <span class="flecha">{fmtTam(p.tamano)}</span>
                        <span class="despues">{p.omitido ?? p.destino ?? (r.accion.tipo === 'papelera' ? 'a la papelera' : 'etiquetar')}</span>
                      </label>
                    )}
                  </For>
                </div>
              </div>
            )}
          </Show>
        </div>
      </div>
    </Dialogo>
  );
}

export function abrirReglas(carpeta: string): void {
  abrirModal((cerrar) => <Reglas carpeta={carpeta} cerrar={cerrar} />);
}
