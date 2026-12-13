// Historial de versiones: activar en una carpeta, ver y restaurar versiones de un archivo y
// recuperar archivos borrados. Restaurar en el sitio guarda antes la versión actual.
import { createMemo, createSignal, For, Show } from 'solid-js';
import { api } from '../api';
import { diffLineas, conContexto } from '../difflineas';
import { bus } from '../estado';
import type { AvanceVersiones, CarpetaVersionada, TextoVersion, Version } from '../tipos';
import { aviso } from '../ui';
import { escapar, fmtFecha, fmtTam, nombreDe, padreDe } from '../util';
import { abrirModal, BotonConfirmar, Dialogo } from './Dialogo';

/** Carpetas versionadas (se usan para decidir qué menús mostrar). */
export let versionadas: CarpetaVersionada[] = [];
export async function refrescarVersionadas(): Promise<void> {
  versionadas = await api.carpetasVersionadas().catch(() => []);
}
export const carpetaVersionada = (ruta: string): CarpetaVersionada | undefined =>
  versionadas.filter((c) => ruta === c.ruta || ruta.startsWith(c.ruta.replace(/[\\/]+$/, '') + (c.ruta.includes('\\') ? '\\' : '/'))).sort((a, b) => b.ruta.length - a.ruta.length)[0];

function htmlDiff(antes: string, despues: string): string {
  return conContexto(diffLineas(antes, despues))
    .map((l) => (l.tipo === '…' ? `<span class="d-hunk">⋯ ${escapar(l.texto)}</span>` : `<span class="${l.tipo === '+' ? 'd-mas' : l.tipo === '-' ? 'd-menos' : 'd-ctx'}">${l.tipo}${escapar(l.texto) || ' '}</span>`))
    .join('');
}

function HistorialArchivo(props: { ruta: string; cerrar: () => void }) {
  const [lista, setLista] = createSignal<Version[] | null>(null);
  const [elegida, setElegida] = createSignal<Version | null>(null);
  const [texto, setTexto] = createSignal<TextoVersion | null>(null);
  const [actual, setActual] = createSignal<string | null>(null);
  const [comparar, setComparar] = createSignal(true);
  const [error, setError] = createSignal('');
  api.versionesDe(props.ruta).then((v) => {
    setLista(v);
    if (v.length) void elegir(v[0]);
  }, (e) => setError(String(e)));
  api.leerTexto(props.ruta).then(setActual, () => setActual(null));

  const elegir = async (v: Version) => {
    setElegida(v);
    setTexto(null);
    try {
      setTexto(await api.textoVersion(v.id));
    } catch (e) {
      setError(String(e));
    }
  };
  const restaurar = async (comoCopia: boolean) => {
    const v = elegida();
    if (!v) return;
    try {
      const r = await api.restaurarVersion(v.id, comoCopia);
      aviso(comoCopia ? `Copia creada: ${nombreDe(r)}` : 'Versión restaurada · la anterior quedó guardada en el historial');
      bus.emit('cambios', [padreDe(r)]);
      props.cerrar();
    } catch (e) {
      setError(String(e));
    }
  };
  const vista = createMemo(() => {
    const t = texto();
    if (!t || t.binario) return '';
    const a = actual();
    return comparar() && a !== null ? htmlDiff(t.texto, a) : `<span class="d-ctx">${escapar(t.texto)}</span>`;
  });

  return (
    <Dialogo
      titulo={`Versiones de ${nombreDe(props.ruta)}`}
      ancho={1040}
      alCerrar={props.cerrar}
      pie={
        <Show when={elegida()}>
          <button class="sec" onClick={props.cerrar}>Cerrar</button>
          <button class="sec" onClick={() => void restaurar(true)}>Guardar como copia</button>
          <button onClick={() => void restaurar(false)}>Restaurar esta versión</button>
        </Show>
      }
    >
      <Show when={error()}><div class="aviso-error">{error()}</div></Show>
      <Show when={lista()} fallback={<div class="progreso-caja"><div class="giro" />Cargando versiones…</div>}>
        {(l) => (
          <Show when={l().length} fallback={<div class="vacio-p">Este archivo todavía no tiene versiones guardadas.</div>}>
            <div class="versiones">
              <div class="versiones-lista">
                <For each={l()}>
                  {(v, i) => (
                    <button class="version" classList={{ on: elegida()?.id === v.id }} onClick={() => void elegir(v)}>
                      <b>{fmtFecha(v.guardado)}</b>
                      <small>{i() === 0 ? 'la más reciente · ' : ''}{fmtTam(v.tamano)}</small>
                    </button>
                  )}
                </For>
              </div>
              <div class="versiones-vista">
                <Show when={texto()} fallback={<div class="progreso-caja"><div class="giro" />Leyendo…</div>}>
                  {(t) => (
                    <Show when={!t().binario} fallback={<div class="vacio-p">Archivo binario: se puede restaurar, pero no mostrar.</div>}>
                      <label class="casilla-l"><input type="checkbox" checked={comparar()} disabled={actual() === null} onChange={(e) => setComparar(e.currentTarget.checked)} /> Comparar con el archivo actual</label>
                      <pre class="diff" innerHTML={vista()} />
                      <Show when={t().truncado}><small>Se muestra solo el principio.</small></Show>
                    </Show>
                  )}
                </Show>
              </div>
            </div>
          </Show>
        )}
      </Show>
    </Dialogo>
  );
}

export function abrirVersiones(ruta: string): void {
  abrirModal((cerrar) => <HistorialArchivo ruta={ruta} cerrar={cerrar} />);
}

const DIAS: [number, string][] = [[7, '7 días'], [30, '30 días'], [90, '3 meses'], [365, '1 año']];

function HistorialCarpeta(props: { carpeta: string; cerrar: () => void }) {
  const [config, setConfig] = createSignal<CarpetaVersionada | undefined>(carpetaVersionada(props.carpeta));
  const [dias, setDias] = createSignal(30);
  const [maxMb, setMaxMb] = createSignal(50);
  const [avance, setAvance] = createSignal<AvanceVersiones | null>(null);
  const [eliminados, setEliminados] = createSignal<Version[]>([]);
  const [error, setError] = createSignal('');
  const cargarEliminados = () => config() && api.versionesEliminadas(props.carpeta).then(setEliminados, () => {});
  void cargarEliminados();

  const activar = async () => {
    setError('');
    setAvance({ archivos: 0, guardados: 0 });
    try {
      await api.activarVersiones(props.carpeta, dias(), maxMb(), setAvance);
      await refrescarVersionadas();
      setConfig(carpetaVersionada(props.carpeta));
      aviso('Historial de versiones activado');
    } catch (e) {
      setError(String(e));
    } finally {
      setAvance(null);
    }
  };
  const desactivar = async (borrar: boolean) => {
    try {
      await api.desactivarVersiones(config()!.ruta, borrar);
      await refrescarVersionadas();
      aviso(borrar ? 'Historial desactivado y borrado' : 'Historial desactivado (las versiones guardadas se conservan)');
      props.cerrar();
    } catch (e) {
      setError(String(e));
    }
  };
  const recuperar = async (v: Version) => {
    try {
      await api.restaurarVersion(v.id, false);
      aviso(`Recuperado: ${nombreDe(v.ruta)}`);
      bus.emit('cambios', [padreDe(v.ruta)]);
      void cargarEliminados();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <Dialogo titulo="Historial de versiones" ancho={760} alCerrar={props.cerrar}>
      <div class="fila-campos"><span class="ruta-txt" title={props.carpeta}>📁 {props.carpeta}</span></div>
      <Show when={error()}><div class="aviso-error">{error()}</div></Show>
      <Show
        when={config()}
        fallback={
          <>
            <p class="nota">
              Hialo guardará una copia de cada archivo de esta carpeta cada vez que cambie, para que puedas volver a una versión anterior o
              recuperar un archivo borrado. El contenido repetido se guarda una sola vez. Se excluyen <code>.git</code>, <code>node_modules</code>,
              compilaciones y temporales.
            </p>
            <div class="fila-campos">
              <label>Conservar</label>
              <select value={dias()} onChange={(e) => setDias(Number(e.currentTarget.value))}>
                <For each={DIAS}>{([v, t]) => <option value={v}>{t}</option>}</For>
              </select>
              <label>Archivos de hasta</label>
              <select value={maxMb()} onChange={(e) => setMaxMb(Number(e.currentTarget.value))}>
                <For each={[10, 50, 200, 1000]}>{(v) => <option value={v}>{v >= 1000 ? '1 GB' : `${v} MB`}</option>}</For>
              </select>
              <span class="flex" />
              <button disabled={!!avance()} onClick={() => void activar()}>Activar</button>
            </div>
            <Show when={avance()}>
              {(a) => <div class="progreso-caja"><div class="giro" /><div><b>Guardando la versión inicial…</b><small> {a().archivos.toLocaleString('es')} archivos revisados</small></div></div>}
            </Show>
          </>
        }
      >
        {(c) => (
          <>
            <p class="nota">
              Activado{c().ruta !== props.carpeta ? ` en ${c().ruta}` : ''}: {c().archivos.toLocaleString('es')} archivos, {c().versiones.toLocaleString('es')} versiones
              ({fmtTam(c().bytes)}). Se conservan {c().dias} días y siempre las tres últimas de cada archivo.
            </p>
            <h4 class="sub-modal">Archivos borrados que se pueden recuperar</h4>
            <Show when={eliminados().length} fallback={<div class="vacio-p">No hay archivos borrados en el historial.</div>}>
              <div class="grupos-dup">
                <div class="grupo-dup">
                  <For each={eliminados()}>
                    {(v) => (
                      <div class="copia">
                        <span class="copia-ruta" title={v.ruta}>{nombreDe(v.ruta)} <small>{padreDe(v.ruta)}</small></span>
                        <span class="copia-fecha">{fmtFecha(v.guardado)}</span>
                        <button class="enlace" onClick={() => void recuperar(v)}>Recuperar</button>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            </Show>
            <div class="fila-campos fin">
              <button class="sec" onClick={() => void desactivar(false)}>Desactivar y conservar lo guardado</button>
              <BotonConfirmar texto="Desactivar y borrar el historial" accion={() => void desactivar(true)} />
            </div>
          </>
        )}
      </Show>
    </Dialogo>
  );
}

export function abrirHistorialCarpeta(carpeta: string): void {
  if (carpeta.startsWith('marca:')) return;
  abrirModal((cerrar) => <HistorialCarpeta carpeta={carpeta} cerrar={cerrar} />);
}
