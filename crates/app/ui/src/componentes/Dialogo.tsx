// Ventana modal reutilizable para las herramientas (reglas, duplicados, renombrado…).
// Mientras hay una abierta, los atajos de la lista no se aplican (ver `modalAbierto` en main.ts).
import { onCleanup, onMount, type JSX } from 'solid-js';
import { render } from 'solid-js/web';

export function Dialogo(props: { titulo: string; ancho?: number; alCerrar: () => void; pie?: JSX.Element; children: JSX.Element }) {
  let hoja!: HTMLElement;
  const tecla = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      props.alCerrar();
    }
  };
  onMount(() => {
    window.addEventListener('keydown', tecla, true);
    hoja.querySelector<HTMLElement>('input, select, button')?.focus();
  });
  onCleanup(() => window.removeEventListener('keydown', tecla, true));
  return (
    <div class="modal" onPointerDown={(e) => e.target === e.currentTarget && props.alCerrar()}>
      <section class="modal-hoja" ref={hoja} style={{ width: `min(${props.ancho ?? 760}px, 94vw)` }}>
        <header class="modal-cab">
          <h3>{props.titulo}</h3>
          <button class="icono" title="Cerrar (Esc)" onClick={() => props.alCerrar()}>
            ✕
          </button>
        </header>
        <div class="modal-cuerpo">{props.children}</div>
        {props.pie && <footer class="modal-pie">{props.pie}</footer>}
      </section>
    </div>
  );
}

/** Monta un componente modal en el documento y devuelve cómo cerrarlo. */
export function abrirModal(crear: (cerrar: () => void) => JSX.Element): () => void {
  const cont = document.createElement('div');
  document.body.append(cont);
  let desmontar = () => {};
  const cerrar = () => {
    desmontar();
    cont.remove();
  };
  desmontar = render(() => crear(cerrar), cont);
  return cerrar;
}

export const modalAbierto = (): boolean => !!document.querySelector('.modal');
