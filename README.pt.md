# MarkdownEDI

[English](README.md) · [日本語](README.ja.md) · [简体中文](README.zh.md) · [Español](README.es.md) · [हिन्दी](README.hi.md) · [العربية](README.ar.md) · **Português**

Um editor de Markdown para desktop Windows, construído com Tauri 2 + React.

## Recursos

- **Pré-visualização de Markdown** — renderização em tempo real, com tabelas GFM, realce de código e diagramas Mermaid
- **Modo de edição de tabelas** — edite tabelas célula por célula com uma interface parecida com o Excel
- **Barra de formatação** — negrito, itálico, títulos, listas, código, links e mais (Ctrl+B / Ctrl+I)
- **Sincronização de rolagem** — mantém as posições de rolagem do editor e da pré-visualização sincronizadas
- **Localizar e substituir** — funciona tanto no modo de pré-visualização (texto completo) quanto no modo de edição de tabelas
- **Configurações de fonte e exibição** — fontes ajustáveis (incluindo fontes japonesas como Meiryo, Yu Gothic, MS PMincho), tamanho da fonte e altura da linha
- **Exportação** — PDF, HTML, Word (.docx) e cópia rica (formatada) para a área de transferência
- **Conversão por linha de comando** — converta arquivos `.md` ou pastas (com `-r`) para HTML sem abrir a interface gráfica ([Uso pela linha de comando](#uso-pela-linha-de-comando))
- **Árvore de arquivos** — abra uma pasta e navegue/alterne entre arquivos `.md`
- **Tema** — alternância claro / escuro
- **Ocultar editor** — alterne para o modo somente pré-visualização (Ctrl+\\)
- **Desfazer / Refazer** — histórico das operações de edição
- **Assistente de IA** (opcional) — transforme o texto selecionado (traduzir, resumir, revisar, tópicos) e gere diagramas Mermaid a partir de uma descrição, usando sua própria chave de API
- **Interface multilíngue** — 7 idiomas (English, 日本語, 简体中文, Español, हिन्दी, العربية, Português), detectados automaticamente a partir do idioma do seu sistema operacional e alteráveis a qualquer momento nas Configurações

## Download

**Portável de 64 bits para Windows (não requer instalação):**

[MarkdownEDI-v1.0.0.exe.dat](https://github.com/taka-toku/MarkdownEDI/raw/main/MarkdownEDI-v1.0.0.exe.dat)

> Distribuído com a extensão `.dat` para ambientes em que downloads das GitHub Releases são bloqueados.

### Passos de configuração
1. Baixe pelo link acima
2. Renomeie o arquivo para `MarkdownEDI.exe`
3. **Clique com o botão direito no exe → Propriedades → marque "Desbloquear" em "Segurança: Este arquivo veio de…" → OK**
4. Dê um duplo clique para executar

## Configuração de desenvolvimento

```powershell
cd markdown-sheet
npm install
npm run tauri dev
```

## Build (instalador MSI)

```powershell
cd markdown-sheet
npm run tauri build
```

Os artefatos do build são gravados em `src-tauri/target/release/bundle/msi/`.

## Pilha de tecnologias

| Item | Detalhes |
| --- | --- |
| Framework | Tauri 2 + React 19 |
| Linguagem | TypeScript |
| Ferramenta de build | Vite 8 |
| Analisador de Markdown | marked v18 (GFM) |
| Diagramas | Mermaid v11 |
| Realce de sintaxe | highlight.js |
| Exportação de PDF | html2pdf.js |
| Internacionalização | i18n personalizado e leve (7 idiomas, sem dependências em tempo de execução) |

## Uso pela linha de comando

Converte Markdown para HTML sem abrir a interface gráfica. A conversão só é executada quando `-o` é informado.

```bash
# Arquivo único
MarkdownEDI notes.md -o notes.html

# Todos os .md / .markdown diretamente dentro de uma pasta
MarkdownEDI docs -o docs-html

# Converte também as subpastas, mantendo a estrutura na pasta de saída
MarkdownEDI docs -o docs-html -r
```

- `-o`, `--output <PATH>`: arquivo de saída (entrada de arquivo) ou pasta de saída (entrada de pasta). Obrigatório para converter.
- `-r`, `--recursive`: somente para entrada de pasta; inclui as subpastas. Pastas ocultas são ignoradas.
- `MarkdownEDI notes.md` sem `-o` continua abrindo a interface gráfica.
- Uma pasta de entrada sem `-o` gera erro.

A ferramenta exibe cada arquivo convertido e termina com código de saída 1 se algum arquivo falhar.

Fórmulas (`$...$`, `$$...$$`, ```` ```math ````) e diagramas Mermaid são incorporados ao HTML gerado, então funcionam sem conexão. Blocos de código recebem realce de sintaxe com [syntect](https://github.com/trishume/syntect) (cores inline).

## Atalhos de teclado

| Tecla | Ação |
| --- | --- |
| Ctrl+S | Salvar |
| Ctrl+Z | Desfazer |
| Ctrl+Y | Refazer |
| Ctrl+B | Negrito |
| Ctrl+I | Itálico |
| Ctrl+F / Ctrl+H | Localizar e substituir |
| Ctrl+Shift+C | Cópia rica |
| Ctrl+\\ | Alternar editor |
| F11 | Pré-visualização em tela cheia |

## Internacionalização

A interface é fornecida em 7 idiomas. No primeiro início, o aplicativo detecta o idioma do seu sistema operacional e retorna para o inglês caso ele não seja suportado. Você pode alterar o idioma a qualquer momento em **Configurações → Idioma**; a escolha é lembrada.

As traduções ficam em [markdown-sheet/src/i18n/locales/](markdown-sheet/src/i18n/locales/) — um arquivo por idioma, todos baseados nas chaves de `en.ts` (a fonte da verdade). Para adicionar um idioma, crie um novo `<code>.ts` implementando todas as chaves de `en.ts` e registre-o em [markdown-sheet/src/i18n/index.tsx](markdown-sheet/src/i18n/index.tsx).

---

## Arquitetura

### Estrutura geral

```mermaid
graph LR
    subgraph TAURI["Tauri 2 desktop app"]
        subgraph RUST["Rust backend"]
            CMD["File operations\n(read / save)"]
            RPARSER["Text formatting / conversion"]
            CMD --- RPARSER
        end

        IPC{{"Integration"}}

        subgraph WEBVIEW["UI layer — React 19 + TypeScript"]
            APP["Main logic\n(state, history, sync, etc.)"]

            subgraph COMP["UI components"]
                TBR["Toolbar"]
                FT["File list"]
                MP["Preview"]
                TE["Table editing"]
                SR["Search & replace"]
            end

            subgraph HOOKS["Shared logic"]
                UTE["Table edit helpers"]
                UUR["Undo / redo"]
                MDPJS["Text parsing (markdownParser.ts)"]
            end

            subgraph EXTLIB["External libraries"]
                MRK["Text → readable format"]
                MRM["Diagram / chart rendering"]
                HJS["Code syntax highlighting"]
                H2P["PDF export"]
            end
        end
    end

    subgraph OS["Computer"]
        FS[("File storage")]
        DLG["File picker"]
        CLIP["Copy & paste"]
    end

    RUST <--> IPC
    IPC <--> APP
    APP --> COMP
    APP --> HOOKS
    MP --> EXTLIB
    UTE --> UUR
    APP <-->|"File access"| FS
    APP <-->|"Dialogs"| DLG
    APP -->|"Copy"| CLIP
```

### Fluxo de dados

```mermaid
flowchart LR
    FILE[".md file"]

    subgraph LOAD["File loading"]
        IPC1["invoke(read_markdown_file)"]
        RPARSE["Rust: parse_markdown()\n→ ParsedDocument\n  lines / tables"]
    end

    subgraph STATE["App State"]
        CONTENT["content\n(raw markdown)"]
        TABLES["tables\n(MarkdownTable[])"]
    end

    subgraph PREVIEW_FLOW["Preview rendering"]
        NORM["normalizeTableLines()\nremove blank table rows"]
        MARKED["marked()\nGFM → HTML"]
        MERMAID["mermaid.render()\nSVG generation"]
        HTML["Rendered HTML"]
    end

    subgraph TABLE_FLOW["Table editing"]
        TABLED["Inline cell editing\n(MarkdownPreview)"]
        UNDO["Undo stack\n(App.tsx)"]
        REBUILD["rebuildDocument()\nMarkdown rebuild"]
    end

    subgraph EXPORT["Export"]
        PDF["PDF\nhtml2pdf.js"]
        HTMLEXP["HTML file"]
        CLIP["Rich clipboard\n(PPT/Excel)"]
        SVG["Mermaid SVG"]
    end

    FILE --> IPC1 --> RPARSE --> CONTENT & TABLES
    CONTENT --> NORM --> MARKED --> MERMAID --> HTML
    TABLES --> TABLED --> UNDO --> REBUILD
    REBUILD -->|"invoke / writeTextFile"| FILE
    HTML --> PDF & HTMLEXP & CLIP
    MERMAID --> SVG
```

### Árvore de componentes

```mermaid
graph TD
    App["App.tsx\ncontent / tables / activeFile\neditorVisible / syncScroll"]

    App --> Toolbar["Toolbar\nSave, Undo, Theme, Export"]
    App --> FileTree["FileTree\n.md file list"]
    App --> SearchReplace["SearchReplace\ntext mode / table mode"]
    App --> MarkdownPreview["MarkdownPreview\nmarked + mermaid + hljs\nfont / line-height settings\ninline cell editing"]
    App --> TableContextMenu["TableContextMenu\nCSV export, add/remove rows & cols"]
```

## Agradecimentos

Este repositório é um fork de [5843435/markdown-sheet](https://github.com/5843435/markdown-sheet). Agradecemos ao autor original por criar o projeto.

## Licença

Publicado sob a [Licença MIT](LICENSE).
