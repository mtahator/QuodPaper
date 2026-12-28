"""The first set: the finder is mended with it. All text and equations are made up."""

from make import Text, eq, rows

PAR = "\n\n"


def flow(seed, *parts, words=4):
    """Prose around every equation. A part may be a string of LaTeX of its own."""
    text, out = Text(seed), []
    for i, p in enumerate(parts):
        out += [text(words), p] if not isinstance(p, str) else [p]
        if i % 3 == 2:
            out.append(PAR)
    return [*out, text(6)]


FIGURE = r"""
\begin{figure}[%s]\centering
\setlength{\unitlength}{1pt}
\begin{picture}(200,90)
\put(10,10){\vector(1,0){180}}\put(10,10){\vector(0,1){75}}
\put(20,20){\line(2,1){120}}\put(20,70){\line(4,-1){150}}
\put(150,72){$y=f(x)$}\put(95,0){$x/L$}
\end{picture}
\caption{The two branches of the solution for a small slope.}\end{figure}
"""
TABLE = r"""
\begin{table}[%s]\centering
\caption{Values used in the runs.}
\begin{tabular}{lccc}\hline
Case & $\alpha$ & $n$ & $\sigma^{2}$ \\ \hline
A & 0.31 & 120 & $1.2\times10^{-3}$ \\
B & 0.42 & 240 & $0.9\times10^{-3}$ \\
C & 0.55 & 480 & $0.7\times10^{-3}$ \\ \hline
\end{tabular}\end{table}
"""

DOCUMENTS = [
    {
        "name": "one-column",
        "options": "11pt",
        "blocks": flow(
            1,
            r"\section{Introduction}",
            eq(r"\frac{\partial c}{\partial t}+v\frac{\partial c}{\partial x}=D\frac{\partial^{2}c}{\partial x^{2}}-kc,", "1"),
            eq(r"E=\tfrac{1}{2}m v^{2}+m g h", "2"),
            eq(r"s_{n}=a+b", None, "short", "plain"),
            eq(r"\int_{0}^{L}w(x)\left(\frac{du}{dx}\right)^{2}dx\le C\sum_{j=1}^{N}h_{j}\,|r_{j}|^{2}", "3", "tall"),
            r"\section{Two terms}",
            eq(r"q=-\kappa\nabla T", "4", "short"),
            rows("align", [((r"a_{k}", r"=\frac{1}{n}\sum_{i=1}^{n}x_{i}^{k},"), "5"), ((r"b_{k}", r"=\sqrt{a_{2k}-a_{k}^{2}}."), "6")]),
            eq(r"\hat{\theta}=\arg\min_{\theta}\;\sum_{i=1}^{n}\bigl(y_{i}-f(x_{i};\theta)\bigr)^{2}+\lambda\|\theta\|_{1}", None, "plain"),
            eq(r"H(p)=-\sum_{z\in Z}p(z)\log p(z)", "7"),
        ),
    },
    {
        "name": "two-columns",
        "options": "10pt,twocolumn",
        "preamble": r"\usepackage{times}\setlength{\columnsep}{18pt}\setlength{\textwidth}{7in}\setlength{\oddsidemargin}{-0.25in}\setlength{\topmargin}{-0.5in}\setlength{\textheight}{9.2in}",
        "blocks": flow(
            2,
            r"\section{Model}",
            eq(r"x_{t+1}=A x_{t}+B u_{t}+w_{t},", "1"),
            eq(r"J(u)=\sum_{t=0}^{T}\left(x_{t}^{\top}Q x_{t}+u_{t}^{\top}R u_{t}\right)", "2", "wide"),
            eq(r"u_{t}=-K x_{t}", "3", "short"),
            eq(r"P=Q+A^{\top}PA-A^{\top}PB(R+B^{\top}PB)^{-1}B^{\top}PA", "4", "wide"),
            rows("align", [((r"x_{k}", r"=F x_{k-1}+q_{k},"), "5a"), ((r"y_{k}", r"=H x_{k}+r_{k},"), "5b")]),
            eq(r"\gamma=\frac{1}{1+\exp(-\beta z)}", None, "plain"),
            r"\section{Bounds}",
            eq(r"\Pr\bigl(|\bar{X}-\mu|\ge\epsilon\bigr)\le 2\exp\left(-\frac{2n\epsilon^{2}}{(b-a)^{2}}\right)", "6"),
            rows("multline", [(r"V(x_{t+1})-V(x_{t})\le-\alpha\|x_{t}\|^{2}+2x_{t}^{\top}A^{\top}Pw_{t}", None), (r"{}+w_{t}^{\top}Pw_{t}+\eta\|u_{t}\|^{2}", "7")], "wide"),
            eq(r"f(x)=\begin{cases}x^{2}, & x\ge 0,\\ -x, & x<0.\end{cases}", "8", "cases"),
            eq(r"\rho=\frac{\lambda}{\mu}<1", "9", "short"),
            eq(r"M=\begin{bmatrix}m_{11}&m_{12}\\ m_{21}&m_{22}\end{bmatrix}", "10", "matrix"),
        ),
    },
    {
        "name": "no-numbers",
        "options": "12pt",
        "preamble": r"\usepackage{lmodern}\usepackage[T1]{fontenc}",
        "blocks": flow(
            3,
            r"\section{Setting}",
            eq(r"\|T x-T y\|\le q\,\|x-y\|,\qquad 0<q<1.", None, "plain"),
            eq(r"\lim_{n\to\infty}\frac{1}{n}\sum_{k=1}^{n}g(X_{k})=\int g\,d\pi", None, "plain", "tall"),
            rows("align*", [((r"(x+y)^{3}", r"=x^{3}+3x^{2}y+3xy^{2}+y^{3}"), None), ((r"", r"\ge x^{3}+y^{3}."), None)], "plain"),
            eq(r"\mathcal{L}\{f\}(s)=\int_{0}^{\infty}e^{-st}f(t)\,dt", None, "plain", "tall"),
            r"\section{Result}",
            eq(r"\phi\circ\psi=\mathrm{id}_{M}", None, "plain", "short"),
            eq(r"A=\begin{pmatrix}1&0&2\\0&3&0\\4&0&5\end{pmatrix}", None, "plain", "matrix"),
            eq(r"\binom{n}{k}=\frac{n!}{k!\,(n-k)!}", None, "plain"),
            eq(r"\Gamma(z+1)=z\,\Gamma(z)", None, "plain", "short"),
        ),
    },
    {
        "name": "appendix",
        "options": "11pt",
        "preamble": r"\usepackage{palatino}",
        "blocks": flow(
            4,
            r"\appendix\section{Proofs}",
            eq(r"g(r)=\frac{r^{2}-1}{r^{2}+1}", "A.1"),
            eq(r"\int_{\Omega}\nabla u\cdot\nabla v\,dx=\int_{\Omega}f v\,dx\quad\text{for all }v\in V", "A.2", "tall"),
            rows("align", [((r"\alpha", r"=\frac{p}{p+q},"), "A.3a"), ((r"\beta", r"=\frac{q}{p+q},"), "A.3b"), ((r"\gamma", r"=1-\alpha\beta."), "A.3c")]),
            eq(r"R_{0}=\beta N/\nu", "A.4", "short"),
            r"\section{More terms}",
            eq(r"\det(\mathbf{M}-\lambda\mathbf{I})=0", "B.1"),
            eq(r"\tilde{K}_{ij}=\delta_{ij}\,\sigma^{2}+\exp\left(-\frac{\|s_{i}-s_{j}\|}{\ell}\right)", "B.2"),
            eq(r"\begin{aligned}\dot{S}&=-\beta S I,\\ \dot{I}&=\beta S I-\nu I,\\ \dot{R}&=\nu I\end{aligned}", "B.3", "lines"),
        ),
    },
    {
        "name": "supplement",
        "options": "10pt,twocolumn",
        "blocks": flow(
            5,
            r"\section*{Supplementary notes}",
            eq(r"\Delta G=\Delta H-T\Delta S", "S1", "short"),
            eq(r"k=\frac{k_{B}T}{h}\exp\left(-\frac{\Delta G^{\ddagger}}{RT}\right)", "S2"),
            eq(r"\theta=\frac{Kp}{1+Kp}", "S3"),
            rows("align", [((r"r_{1}", r"=k_{1}c_{A}c_{B},"), "S4"), ((r"r_{2}", r"=k_{2}c_{C}^{2}-k_{-2}c_{D},"), "S5"), ((r"r_{3}", r"=k_{3}c_{D}."), "S6")]),
            eq(r"\frac{dc_{A}}{dt}=-r_{1}", "S7"),
            eq(r"\ln\frac{c}{c_{0}}=-k t", "3a"),
            eq(r"c(t)=c_{0}e^{-kt}\left[1+\frac{k t}{2}+\mathcal{O}(t^{2})\right]", "3b"),
            FIGURE % "t",
            eq(r"n(E)=\frac{1}{e^{(E-\mu)/k_{B}T}+1}", "S8"),
        ),
    },
    {
        "name": "left-numbers",
        "options": "11pt,leqno",
        "blocks": flow(
            6,
            r"\section{Groups}",
            eq(r"\ker\varphi=\{g\in G:\varphi(g)=e\}", "1.1"),
            eq(r"|G|=|Z(G)|+\sum_{i}[G:C_{G}(g_{i})]", "1.2", "tall"),
            rows("align", [((r"\varphi(ab)", r"=\varphi(a)\varphi(b),"), "1.3"), ((r"\varphi(a^{-1})", r"=\varphi(a)^{-1}."), "1.4")]),
            eq(r"0\to A\to B\to C\to 0", "1.5", "short"),
            eq(r"\zeta(s)=\prod_{p}\frac{1}{1-p^{-s}}=\sum_{n\ge1}\frac{1}{n^{s}}", "1.6", "tall"),
            eq(r"\chi(M)=\sum_{k}(-1)^{k}\operatorname{rank}H_{k}(M)", None, "plain", "tall"),
        ),
    },
    {
        "name": "close-together",
        "options": "11pt",
        "blocks": [
            *flow(
                7,
                r"\section{Equations close together}",
                eq(r"m\ddot{x}+c\dot{x}+kx=F(t)", "1"),
            ),
            "and",
            eq(r"\omega_{0}=\sqrt{k/m},", "2", "close"),
            "with",
            eq(r"\zeta=\frac{c}{2\sqrt{km}}.", "3", "close"),
            *flow(8, eq(r"X(\omega)=\frac{F_{0}/k}{\sqrt{(1-r^{2})^{2}+(2\zeta r)^{2}}}", "4")),
            rows("gather", [(r"\sum_{i}\alpha_{i}=1,", "5"), (r"\sum_{i}\alpha_{i}\beta_{i}=\tfrac{1}{2},", "6"), (r"\sum_{i,j}\alpha_{i}a_{ij}\beta_{j}=\tfrac{1}{6}.", "7")], "close"),
            *flow(
                9,
                rows("align", [((r"L", r"=\sum_{i=1}^{n}\log\sigma(z_{i})"), None), ((r"", r"\quad+\frac{\lambda}{2}\sum_{j=1}^{d}\theta_{j}^{2}"), None), ((r"", r"\quad+\mu\,\bigl(1-\textstyle\sum_{j}\theta_{j}\bigr)"), "8")]),
                eq(r"\begin{aligned}\Phi(a,b)&=\int_{a}^{b}\frac{ds}{\sqrt{1-s^{2}}}\\&=\arcsin b-\arcsin a\end{aligned}", "9", "lines"),
            ),
        ],
    },
    {
        "name": "beside-things",
        "options": "10pt,twocolumn",
        "preamble": r"\usepackage{bookman}",
        "blocks": flow(
            10,
            r"\section{Measurements}",
            eq(r"\eta=\frac{Q_{out}}{Q_{in}}", "1"),
            TABLE % "h",
            eq(r"\bar{x}=\frac{1}{n}\sum_{i=1}^{n}x_{i}", "2"),
            FIGURE % "h",
            eq(r"\chi^{2}=\sum_{i=1}^{n}\frac{(O_{i}-E_{i})^{2}}{E_{i}}", "3", "tall"),
            eq(r"y=\beta_{0}+\beta_{1}x+\varepsilon", "4", "short"),
            TABLE % "t",
            rows("align", [((r"s^{2}", r"=\frac{1}{n-1}\sum_{i=1}^{n}(x_{i}-\bar{x})^{2},"), "5"), ((r"t", r"=\frac{\bar{x}-\mu}{s/\sqrt{n}}."), "6")]),
            eq(r"F=\frac{MS_{B}}{MS_{W}}", None, "plain"),
        ),
    },
    {
        "name": "over-the-page",
        "options": "11pt",
        "preamble": r"\allowdisplaybreaks\setlength{\textheight}{5.2in}",
        "blocks": flow(
            11,
            r"\section{Long steps}",
            rows(
                "align",
                [
                    ((r"I_{n}", r"=\int_{0}^{\pi/2}\sin^{n}x\,dx"), None),
                    ((r"", r"=\bigl[-\cos x\sin^{n-1}x\bigr]_{0}^{\pi/2}+(n-1)\int_{0}^{\pi/2}\cos^{2}x\sin^{n-2}x\,dx"), None),
                    ((r"", r"=(n-1)\int_{0}^{\pi/2}(1-\sin^{2}x)\sin^{n-2}x\,dx"), None),
                    ((r"", r"=(n-1)I_{n-2}-(n-1)I_{n}."), "1"),
                ],
                "split",
            ),
            eq(r"I_{n}=\frac{n-1}{n}I_{n-2}", "2"),
            eq(r"W_{n}=\prod_{k=1}^{n}\frac{4k^{2}}{4k^{2}-1}\to\frac{\pi}{2}", "3", "tall"),
            rows("align", [((r"A_{%d}" % k, r"=\frac{%d}{%d}\,A_{%d}+B_{%d}," % (k, k + 1, k - 1, k)), str(k + 2)) for k in range(2, 8)], "split"),
            eq(r"\log n!=n\log n-n+\tfrac{1}{2}\log(2\pi n)+O(1/n)", None, "plain"),
            words=6,
        ),
    },
    {
        "name": "sans-and-large",
        "options": "10pt",
        "engine": "xelatex",
        "preamble": r"\usepackage{fontspec}\setmainfont{Georgia}\setlength{\parindent}{0pt}\setlength{\parskip}{6pt}",
        "blocks": flow(
            12,
            r"\section{Learning}",
            eq(r"\mathbf{h}_{t}=\tanh\left(\mathbf{W}\mathbf{x}_{t}+\mathbf{U}\mathbf{h}_{t-1}+\mathbf{b}\right)", "1"),
            eq(r"\mathrm{softmax}(\mathbf{z})_{i}=\frac{e^{z_{i}}}{\sum_{j}e^{z_{j}}}", "2"),
            eq(r"\mathcal{L}=-\frac{1}{N}\sum_{n=1}^{N}\sum_{c=1}^{C}y_{nc}\log\hat{y}_{nc}+\frac{\lambda}{2}\|\mathbf{W}\|_{F}^{2}", "3", "tall"),
            eq(r"\mathbb{E}_{x\sim p}[f(x)]\approx\frac{1}{S}\sum_{s=1}^{S}f(x^{(s)})", None, "plain", "tall"),
            eq(r"g_{t}=\nabla_{\theta}\mathcal{L}(\theta_{t})", "4", "short"),
            rows("align", [((r"m_{t}", r"=\beta_{1}m_{t-1}+(1-\beta_{1})g_{t},"), "5"), ((r"v_{t}", r"=\beta_{2}v_{t-1}+(1-\beta_{2})g_{t}^{2},"), "6"), ((r"\theta_{t+1}", r"=\theta_{t}-\eta\,\frac{m_{t}}{\sqrt{v_{t}}+\epsilon}."), "7")]),
            eq(r"\mathrm{Attention}(Q,K,V)=\mathrm{softmax}\left(\frac{QK^{\top}}{\sqrt{d_{k}}}\right)V", "8", "wide"),
        ),
    },
]
