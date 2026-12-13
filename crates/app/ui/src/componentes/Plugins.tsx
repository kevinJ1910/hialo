// Plugins WASM: gestión (instalar, activar, desinstalar), acciones en el menú contextual y la
// revisión de lo que proponen antes de aplicarlo.
import { createSignal, For, Show } from 'solid-js';
import { api } from '../api';
import { bus, estado } from '../estado';
import type { Entrada, InfoPlugin, ManifiestoPlugin, PermisoPlugin, PropuestaNombre, ResultadoPlugin } from '../tipos';
import { aviso, type ItemMenu } from '../ui';
import { padreDe } from '../util';
import { abrirModal, BotonConfirmar, Dialogo } from './Dialogo';

const [instalados, setInstalados] = createSignal<InfoPlugin[]>([]);

export async function refrescarPlugins(): Promise<void> {
  setInstalados(await api.plugins().catch(() => []));
}

const PERMISOS: Record<PermisoPlugin, string> = {
  leer_contenido: 'Leer el texto de los archivos que elijas (hasta 1 MB cada uno)',
  renombrar: 'Proponer nombres nuevos para los elementos que elijas (tú los revisas antes de aplicarlos)',
};

/** Acciones de los plugins activos que encajan con la selección (para el menú contextual). */
export function accionesDePlugins(sel: Entrada[], carpeta: string): ItemMenu[] {
  if (!sel.length) return [];
  const items: ItemMenu[] = [];
  for (const p of instalados().filter((p) => p.activo))
    for (const a of p.acciones) {
      const encaja = sel.every((e) => (e.es_dir ? a.carpetas : !a.extensiones.length || a.extensiones.some((x) => x.replace(/^\./, '').toLowerCase() === e.extension.toLowerCase())));
      if (encaja) items.push({ texto: `${a.nombre}`, icono: '🧩', accion: () => void ejecutar(p, a.id, sel.map((e) => e.ruta), carpeta) });
    }
  return items.slice(0, 8);
}

async function ejecutar(p: InfoPlugin, accion: string, rutas: string[], carpeta: string): Promise<void> {
  let r: ResultadoPlugin;
  try {
    r = await api.ejecutarPlugin(p.id, accion, rutas, carpeta);
  } catch (e) {
    return aviso(`${p.nombre}: ${String(e)}`, true);
  }
  if (r.mensaje) aviso(`${p.nombre}: ${r.mensaje}`);
  if (r.texto) abrirModal((cerrar) => <TextoPlugin plugin={p.nombre} titulo={r.texto!.titulo} contenido={r.texto!.contenido} cerrar={cerrar} />);
  if (r.propuestas.length) abrirModal((cerrar) => <NombresPlugin plugin={p.nombre} propuestas={r.propuestas} cerrar={cerrar} />);
  if (!r.mensaje && !r.texto && !r.propuestas.length) aviso(`${p.nombre} terminó sin cambios`);
}

function TextoPlugin(props: { plugin: string; titulo: string; contenido: string; cerrar: () => void }) {
  // Texto plano: el plugin nunca inyecta HTML en la interfaz.
  return (
    <Dialogo titulo={`🧩 ${props.titulo}`} ancho={760} alCerrar={props.cerrar} pie={<><span class="pie-info">Generado por «{props.plugin}»</span><button onClick={props.cerrar}>Cerrar</button></>}>
      <pre class="texto-plugin">{props.contenido}</pre>
    </Dialogo>
  );
}

export function NombresPlugin(props: { plugin: string; propuestas: PropuestaNombre[]; cerrar: () => void; icono?: string }) {
  const cambios = props.propuestas.filter((p) => p.nuevo !== p.actual);
  const errores = props.propuestas.filter((p) => p.error).length;
  const aplicar = async () => {
    try {
      const n = await api.aplicarNombres(cambios.map((p) => [p.ruta, p.nuevo]));
      aviso(`${n} elemento${n === 1 ? '' : 's'} renombrado${n === 1 ? '' : 's'} · Ctrl+Z para deshacer`);
      bus.emit('cambios', [...new Set(cambios.map((p) => padreDe(p.ruta)))]);
      props.cerrar();
    } catch (e) {
      aviso(String(e), true);
    }
  };
  return (
    <Dialogo
      titulo={`${props.icono ?? '🧩'} Nombres propuestos por «${props.plugin}»`}
      ancho={820}
      alCerrar={props.cerrar}
      pie={
        <>
          <span class="pie-info">{cambios.length} cambios{errores ? ` · ${errores} con errores` : ''}</span>
          <button class="sec" onClick={props.cerrar}>Cancelar</button>
          <button disabled={!cambios.length || errores > 0} onClick={() => void aplicar()}>Aplicar</button>
        </>
      }
    >
      <div class="tabla-previa">
        <For each={props.propuestas}>
          {(p) => (
            <div class="fila-previa" classList={{ igual: p.nuevo === p.actual, mal: !!p.error }} title={p.error ?? ''}>
              <span class="antes">{p.actual}</span>
              <span class="flecha">→</span>
              <span class="despues">{p.nuevo}</span>
              <Show when={p.error}><small class="motivo">{p.error}</small></Show>
            </div>
          )}
        </For>
      </div>
    </Dialogo>
  );
}

function GestorPlugins(props: { carpeta: string; cerrar: () => void }) {
  const [carpeta, setCarpeta] = createSignal(props.carpeta);
  const [revision, setRevision] = createSignal<ManifiestoPlugin | null>(null);
  const [error, setError] = createSignal('');
  const [ocupado, setOcupado] = createSignal(false);

  const revisar = async () => {
    setError('');
    setRevision(null);
    setOcupado(true);
    try {
      setRevision(await api.revisarPlugin(carpeta().trim()));
    } catch (e) {
      setError(String(e));
    } finally {
      setOcupado(false);
    }
  };
  const instalar = async () => {
    setOcupado(true);
    try {
      setInstalados(await api.instalarPlugin(carpeta().trim()));
      aviso(`Plugin «${revision()!.nombre}» instalado y activado`);
      setRevision(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setOcupado(false);
    }
  };
  const activar = async (p: InfoPlugin, activo: boolean) => setInstalados(await api.activarPlugin(p.id, activo).catch((e) => (aviso(String(e), true), instalados())));
  const desinstalar = async (p: InfoPlugin) => {
    try {
      setInstalados(await api.desinstalarPlugin(p.id));
      aviso(`«${p.nombre}» desinstalado (su copia está en la papelera)`);
    } catch (e) {
      aviso(String(e), true);
    }
  };

  return (
    <Dialogo titulo="Plugins" ancho={820} alCerrar={props.cerrar} pie={<><span class="pie-info">Los plugins se ejecutan aislados: sin acceso a archivos, red ni sistema.</span><button onClick={props.cerrar}>Listo</button></>}>
      <Show when={instalados().length} fallback={<p class="nota">No hay plugins instalados.</p>}>
        <div class="lista-plugins">
          <For each={instalados()}>
            {(p) => (
              <div class="plugin">
                <div class="plugin-cab">
                  <b>🧩 {p.nombre}</b> <small>{p.version}{p.autor ? ` · ${p.autor}` : ''}</small>
                  <span class="flex" />
                  <label class="interruptor"><input type="checkbox" checked={p.activo} onChange={(e) => void activar(p, e.currentTarget.checked)} /><span></span>Activo</label>
                  <BotonConfirmar texto="Desinstalar" accion={() => void desinstalar(p)} />
                </div>
                <Show when={p.descripcion}><p class="nota">{p.descripcion}</p></Show>
                <div class="chips-plugin">
                  <For each={p.acciones}>{(a) => <span class="chip-m">{a.nombre}</span>}</For>
                  <For each={p.permisos}>{(x) => <span class="chip-m permiso" title={PERMISOS[x]}>🔑 {x === 'leer_contenido' ? 'Lee contenido' : 'Propone nombres'}</span>}</For>
                </div>
              </div>
            )}
          </For>
        </div>
      </Show>
      <h4 class="sub-modal">Instalar un plugin</h4>
      <p class="nota">Elige la carpeta que contiene <code>hialo-plugin.toml</code> y <code>plugin.wasm</code>.</p>
      <div class="fila-campos">
        <input class="flex" value={carpeta()} onInput={(e) => setCarpeta(e.currentTarget.value)} spellcheck={false} />
        <button class="sec" disabled={!carpeta().trim() || ocupado()} onClick={() => void revisar()}>Revisar</button>
      </div>
      <Show when={error()}><div class="aviso-error">{error()}</div></Show>
      <Show when={revision()}>
        {(m) => (
          <div class="revision-plugin">
            <p><b>{m().nombre}</b> {m().version}{m().autor ? ` · ${m().autor}` : ''}</p>
            <Show when={m().descripcion}><p class="nota">{m().descripcion}</p></Show>
            <p>Añade: {m().acciones.map((a) => a.nombre).join(', ')}</p>
            <p>{m().permisos.length ? 'Pide permiso para:' : 'No pide ningún permiso: solo ve los nombres y tamaños de lo que elijas.'}</p>
            <ul>
              <For each={m().permisos}>{(x) => <li>{PERMISOS[x]}</li>}</For>
            </ul>
            <button disabled={ocupado()} onClick={() => void instalar()}>Instalar y activar</button>
          </div>
        )}
      </Show>
    </Dialogo>
  );
}

/** `carpeta`: sugerencia para instalar (la carpeta seleccionada o la del panel activo). */
export function abrirPlugins(carpeta?: string): void {
  const p = estado.activo;
  const sugerida = carpeta ?? (p?.seleccionadas().find((e) => e.es_dir)?.ruta || p?.ruta || '');
  abrirModal((cerrar) => <GestorPlugins carpeta={sugerida} cerrar={cerrar} />);
}

