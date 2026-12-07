# Bienvenido a Apunte

Apunte abre tus notas **Markdown** en una ventana pequeña y las puedes editar *ahí mismo*, sobre el texto ya formateado. Todo se guarda solo.

![Portada de ejemplo](imagenes/portada.png)

## Lo básico

- Escribe como siempre: `#` para títulos, `-` para listas, `**` para **negrita**.
- Pega o arrastra una imagen y se guarda en la carpeta `imagenes/` junto a la nota.
- **Ctrl + clic** en un enlace lo abre: [la web de Markdown](https://commonmark.org) o [otra nota](Diagramas.md).

### Tareas

- [x] Instalar Apunte
- [x] Abrir esta nota
- [ ] Escribir la primera nota propia

> Consejo: con **Ctrl + /** ves el Markdown tal cual, y con **Ctrl + Mayús + O** el esquema de títulos.

## Atajos

| Atajo | Qué hace |
|---|---|
| `Ctrl + S` | Guarda al instante (igual se guarda solo) |
| `Ctrl + O` | Abre otra nota |
| `Ctrl + N` | Crea una nota nueva |
| `Ctrl + /` | Alterna entre formateado y Markdown |
| `Ctrl + Mayús + O` | Muestra u oculta el esquema |
| `Ctrl + Z` / `Ctrl + Y` | Deshacer / rehacer |

## Código

```rust
fn main() {
    let notas = ["ideas.md", "pendientes.md"];
    for n in notas {
        println!("Abriendo {n}");
    }
}
```

## Un diagrama

```mermaid
flowchart LR
    A[Doble clic en un .md] --> B(Apunte se abre)
    B --> C{¿Editar?}
    C -- Sí --> D[Escribes sobre el texto]
    C -- No --> E[Solo lees]
    D --> F[(Se guarda solo)]
```

## Fórmulas

La energía es $E = mc^2$, y en bloque:

$$
\int_0^1 x^2\,dx = \frac{1}{3}
$$

---

Más ejemplos en [Diagramas](Diagramas.md) y [Lista de compras](Lista%20de%20compras.md).
