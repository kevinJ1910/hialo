// Contenido de un archivo para la vista previa: imagen, PDF, audio, video, Markdown o código.
// Lo usan el panel lateral (Alt+P) y la vista rápida (Espacio).
import { createResource, createSignal, Match, Show, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { api, urlArchivo, urlMiniatura } from '../api';
import type { Entrada } from '../tipos';
import { clasePrevia, icono } from '../util';

export function Contenido(props: { entrada: Entrada; grande?: boolean; alMedir?: (texto: string) => void }) {
  const clase = () => clasePrevia(props.entrada);
  return (
    <div class="contenido" classList={{ grande: !!props.grande }} data-clase={clase()}>
      <Switch fallback={<div class="c-icono">{icono(props.entrada)}</div>}>
        <Match when={clase() === 'imagen'}>
          <Imagen entrada={props.entrada} alMedir={props.alMedir} />
        </Match>
        <Match when={clase() === 'pdf'}>
          {/* WebView2 incluye el visor de PDF de Edge: no hace falta añadir pdf.js. */}
          <iframe class="c-pdf" src={urlArchivo(props.entrada.ruta)} title={props.entrada.nombre} />
        </Match>
        <Match when={clase() === 'audio'}>
          <div class="c-audio">
            <div class="c-icono">{icono(props.entrada)}</div>
            <audio controls preload="metadata" src={urlArchivo(props.entrada.ruta)} />
          </div>
        </Match>
        <Match when={clase() === 'video'}>
          <video
            class="c-video"
            controls
            preload="metadata"
            src={urlArchivo(props.entrada.ruta)}
            onLoadedMetadata={(e) => props.alMedir?.(`${e.currentTarget.videoWidth} × ${e.currentTarget.videoHeight} px · ${duracion(e.currentTarget.duration)}`)}
          />
        </Match>
        <Match when={clase() === 'documento'}>
          <Documento entrada={props.entrada} alMedir={props.alMedir} />
        </Match>
      </Switch>
    </div>
  );
}

function Imagen(props: { entrada: Entrada; alMedir?: (t: string) => void }) {
  // Primero la miniatura (instantánea, en caché) y luego la imagen completa.
  const [src, setSrc] = createSignal(urlMiniatura(props.entrada));
  const completa = new Image();
  completa.onload = () => {
    setSrc(completa.src);
    props.alMedir?.(`${completa.naturalWidth} × ${completa.naturalHeight} px`);
  };
  completa.src = urlArchivo(props.entrada.ruta);
  return <img class="c-img" src={src()} alt="" draggable={false} />;
}

function Documento(props: { entrada: Entrada; alMedir?: (t: string) => void }) {
  const [previa] = createResource(
    () => props.entrada.ruta,
    async (ruta) => {
      const p = await api.previa(ruta);
      props.alMedir?.(p.lenguaje ?? 'Texto');
      return p;
    },
  );
  return (
    <Switch>
      <Match when={previa.error}>
        <div class="c-error">{String(previa.error)}</div>
      </Match>
      <Match when={previa.loading}>
        <div class="c-cargando">Cargando…</div>
      </Match>
      <Match when={previa()}>
        {(p) => (
          <>
            {/* El HTML lo genera Rust y nunca incluye HTML del archivo (ver crates/app/src/previa.rs). */}
            <Switch fallback={<pre class="c-codigo" innerHTML={p().html} />}>
              <Match when={p().tipo === 'markdown' || p().tipo === 'word'}>
                <article class={p().tipo === 'word' ? 'c-md c-word' : 'c-md'} innerHTML={p().html} />
              </Match>
              <Match when={p().tipo === 'hoja'}>
                <div class="c-hoja" innerHTML={p().html} />
              </Match>
            </Switch>
            <Show when={p().truncado}>
              <div class="c-truncado">Se muestra solo el principio del archivo.</div>
            </Show>
          </>
        )}
      </Match>
    </Switch>
  );
}

function duracion(s: number): string {
  if (!isFinite(s)) return '';
  const m = Math.floor(s / 60), seg = Math.round(s % 60);
  return m >= 60 ? `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:${String(seg).padStart(2, '0')}` : `${m}:${String(seg).padStart(2, '0')}`;
}

/** Monta el contenido en un elemento ya existente (desde código sin Solid). Devuelve cómo desmontarlo. */
export function montarContenido(destino: HTMLElement, entrada: Entrada, alMedir?: (t: string) => void): () => void {
  return render(() => <Contenido entrada={entrada} alMedir={alMedir} />, destino);
}
