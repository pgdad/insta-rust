(ns curated
  "Hand-picked grammars, covering every feature and the grammars of
   instaparse's own test suite."
  (:require [clojure.string :as str]))

(def ^:private parse-variants
  [{} {:total true} {:partial true} {:unhide :all} {:unhide :content} {:unhide :tags}
   {:optimize :memory} {:total true :partial true} {:total true :unhide :all}
   {:optimize :memory :unhide :all} {:optimize :memory :partial true}])

(defn- g
  "A grammar with every combination of the given texts and the usual options."
  ([grammar texts] (g grammar {} texts))
  ([grammar options texts]
   {:grammar grammar
    :options options
    :cases (vec (for [t texts, v parse-variants] [t v]))}))

(defn- enlive [{:keys [options] :as entry}]
  (assoc entry :options (assoc options :output-format :enlive)))

(defn- only
  "Overrides the options used for parsing."
  [entry & options]
  (assoc entry :cases (vec (for [t (distinct (map first (:cases entry))), o options] [t o]))))

(def ^:private tokenizer
  "sentence = token (<whitespace> token)*
   whitespace = #'\\s+'
   identifier = #'[a-zA-Z]+'\n")

(def ^:private core
  [(g "S = AB*\nAB = A B\nA = 'a'+\nB = 'b'+" ["aaaaabbbaaaabb" "aaaaabbbaacabb" "ab" "" "ba"])
   (g "S:={AB}  ;\nAB ::= (A, B)\nA : \"a\" + ;\nB ='b' + ;" ["aabab" "b"])
   (g "S = AB*\nAB = #'a'+ #'b'+" ["aabbab" "aab" "c"])
   (g "S = AB*\nAB = 'a'+ 'b'+" ["aaaaabbbaaaabb"])
   (g "S = ('a'+ 'b'+)*" ["aaaaabbbaaaabb"])
   (g "paren-wrapped = '(' seq-of-A-or-B ')'\nseq-of-A-or-B = ('a' | 'b')*" ["(aba)" "(ab" "()"])
   (g "paren-wrapped = <'('> seq-of-A-or-B <')'>\nseq-of-A-or-B = ('a' | 'b')*" ["(aba)" "(ab"])
   (g "paren-wrapped = <'('> ('a' | 'b')* <')'>" ["(aba)" "(ab"])
   (g "paren-wrapped = <'('> seq-of-A-or-B <')'>\n<seq-of-A-or-B> = ('a' | 'b')*" ["(aba)" "(abc)"])
   (g "<paren-wrapped> = <'('> seq-of-A-or-B <')'>\n<seq-of-A-or-B> = ('a' | 'b')*" ["(aba)" "()" "(abc)"])
   (g "plus = plus <'+'> plus | num\nnum = #'[0-9]'+" ["1+2+3+4+5" "1+22" "1+" "+"])
   (g "S = A A\nA = 'a'*" ["aaaaaa" "" "aab"])
   (g "S = A A\nA = #'a*'" ["aaaaaa" "" "b"])
   (g "S = 'a'+" ["aaaaaa" "" "AaA"])
   (g "S = 'a'+" {:string-ci true} ["AaaAaa" "Ab"])
   (g "S = &'ab' ('a' | 'b')+" ["abaaaab" "bbaaaab" "aba"])
   (g "S = !'ab' ('a' | 'b')+" ["abaaaab" "bbaaaab" "c"])
   (g "S = &(A 'c') 'a'+ B\nA = 'a' A? 'b'\n<B> = 'b' B? 'c'" ["aaabbbccc" "aabbc" "abbc" "aabbcc"])
   (g "S = &(A 'c') 'a'+ B !('a' / 'b' / 'c')\nA = 'a' A? 'b'\n<B> = 'b' B? 'c'" ["aabbcc" "aabbccc"])
   (g (str tokenizer "<token> = keyword | identifier\nkeyword = 'cond' | 'defn'") ["defn my cond" "x1"])
   (g (str tokenizer "<token> = keyword | !keyword identifier\nkeyword = 'cond' | 'defn'")
      ["defn my cond" "defnx" "a defn "])
   (g (str tokenizer "<token> = keyword | !keyword identifier
       end-of-string = !#'[\\s\\S]'\nkeyword = ('cond' | 'defn') &(whitespace | end-of-string)")
      ["defn my cond" "defnx my cond" "condo 1"])
   (g (str tokenizer "<token> = keyword | !(keyword (whitespace | end-of-string)) identifier
       end-of-string = !#'[\\s\\S]'\nkeyword = 'cond' | 'defn'")
      ["defn my cond" "defnx cond"])
   (g (str tokenizer "<token> = keyword | !keyword identifier\nkeyword = #'cond\\b' | #'defn\\b'")
      ["defn my cond" "defnx cond"])
   (g (str tokenizer "<token> = keyword / identifier\nkeyword = 'cond' | 'defn'") ["defn my cond"])
   (g "S = Even / Odd\nEven = 'aa'*\nOdd = 'a'+" ["aaaa" "aaa" ""])
   (g "S = token (<ws> token)*\nws = #'\\s+'\nkeyword = 'hello' | 'bye'\nidentifier = #'\\S+'\ntoken = keyword / identifier"
      ["hello world bye" "hell bye "])
   (g "S = Even | Odd\neos = !#'.'\nEven = 'aa'*\nOdd = !(Even eos) 'a'+" ["aaaa" "aaa" ""])
   (g "expr = add-sub
       <add-sub> = mul-div | add | sub
       add = add-sub <'+'> mul-div
       sub = add-sub <'-'> mul-div
       <mul-div> = term | mul | div
       mul = mul-div <'*'> term
       div = mul-div <'/'> term
       <term> = number | <'('> add-sub <')'>
       number = #'[0-9]+'"
      ["1-2/(3-4)+5*6" "1-2/(3-4+5*6" "7" "2*(3"])
   (g "ws = #'\\s+';\nInt = #'[0-9]+';\nDouble = #'[0-9]+\\.[0-9]*|\\.[0-9]+';\n<ConstExpr> = Int | Double;\nInput = ConstExpr <ws> ConstExpr;"
      {:start :Input} ["31 0.2" "1 2" "3 x"])
   (g "S = 'a' S | ''" ["aaaa" "aab"])
   (g "S = S 'a' | Epsilon" ["aaaa" "aab"])
   (g "S = ('a'?)+" ["" "aa" "b"])
   (g "a = b c .\nb = 'b' .\nc = 'c' ." ["bc" "b"])
   (g "S = epsilon" ["" "a"])
   (g "S = #'\\s*'" ["     " "" "a"])
   (g "S = 'a' / eps" ["a" "" "b"])
   (g "S = #'(?i)a+'" ["aAa" "b"])
   (g "f = #'asdf'" ["" "asdf" "asd"])
   (g "Regex = (CharNonRange | Range) +
       Range = Char <'-'> Char
       CharNonRange = Char ! ('-' Char)
       Char = #'[-x]' | 'c' (! 'd') 'x'" ["x-cx" "x-x" "cd"])
   (g "ws-or-comment = #'\\s+' | comment
       comment = '(*' inside-comment* '*)'
       inside-comment =  ( !('*)' | '(*') #'.' ) | comment" ["(* a (*b*) *)" "(* a"])
   (g "ws-or-comments = #'\\s+' | comments
       comments = comment+
       comment = '(*' inside-comment* '*)'
       inside-comment =  !'*)' !'(*' #'.' | comment"
      {:auto-whitespace "whitespace = #'\\s+'"} ["(* a *) (*b*)" " "])])

(def ^:private operators
  [(g "S = 'a' | 'b' 'c' | 'b'" ["a" "bc" "b" "c" "ab"])
   (g "S = ('a' | 'b') / ('b' | 'c')" ["a" "b" "c" "d"])
   (g "S = A / B / C\nA = 'a'\nB = #'[ab]'\nC = #'[abc]'" ["a" "b" "c" "d"])
   (g "S = (A / B)+\nA = 'a'\nB = 'a' 'a'?" ["aaaa" "ab"])
   (g "S = ('a' / 'ab') ('c' / 'bc')" ["abc" "ac" "ab"])
   (g "S = eps / 'a' / eps / 'b'" ["" "a" "b"])
   (g "S = eps | 'a' | eps" ["" "a"])
   (g "S = eps eps" ["" "a"])
   (g "S = eps*" ["" "a"])
   (g "S = !eps" ["" "a"])
   (g "S = &eps 'a'" ["" "a"])
   (g "S = <eps> 'a'" ["" "a"])
   (g "S = #'' 'a'" ["a" ""])
   (g "S = ['a'] {'b'} 'c'+ 'd'?" ["abbccd" "c" "abd" "acd"])
   (g "S = ('a'? 'b'?)*" ["abab" "bb" "" "ac"])
   (g "S = ('a'*)*" ["aa" "" "b"])
   (g "S = ('a'* | 'b')+" ["aab" "b"])
   (g "S = 'a'** 'b'++ 'c'??" ["aabbc" "b"])
   (g "S = <'a' 'b'>* 'c'" ["ababc" "c" "abab"])
   (g "S = <('a' | A) 'b'> A\nA = 'a'" ["aba" "ab"])
   (g "S = <<'a'>> <A>\n<A> = 'a' | <'b'>" ["aa" "ab"])
   (g "S = A <A> A\nA = 'a' <'b'>?" ["ababab" "aaba" "aa"])
   (g "<S> = <'a'>" ["a" "b"])
   (g "S = <'a'*>" ["aaa" "b"])
   (g "<S> = 'a'" ["a" "b" ""])
   (g "<S> = eps" ["" "a"])
   (g "<S> = A B\nA = 'a'\n<B> = 'b' A*" ["aba" "abab" "x"])
   (g "S = &'a' 'a'" ["a" "b"])
   (g "S = 'a' &'b'" ["a" "ab"])
   (g "S = 'a'+ &'b' 'b'" ["aab" "aa"])
   (g "S = !'a' !'b' #'[abc]'" ["a" "b" "c"])
   (g "S = !!'a' 'a'" ["a" "b"])
   (g "S = !&'a' #'.'" ["a" "b"])
   (g "S = &!'a' #'.'" ["a" "b"])
   (g "S = (!'b' #'[abc]')* 'b'?" ["acab" "bb"])
   (g "S = A !A\nA = 'a'+" ["aaa" "aab"])
   (g "S = !S '0'" ["0" "1"])
   (g "S = !A '0'\nA = !S" ["0"])
   (g "S = !A 'abc'\nA = !'b' 'c'" ["abc" "c"])
   (g "S = !A 'abc'\nA = !'b' 'a'" ["abc"])
   (g "S = ('aa'+ | !('aa'+) 'a'+) 'b'" ["aaaab" "aaaaab"])
   (g "S = 'aa'+ / 'a'+" ["aaaa" "aaaaa"])
   (g "S = ('aa'+ / 'a'+) 'b'" ["aaaab" "aaaaab"])
   (g "S = A | A | A\nA = S 'a' | 'a'" ["aaa" "aab"])
   (g "S = 'b' | S S | S S S" ["b" "bb" "bbb" "bbbb" "bba"])
   (g "S = '(' ')' | '(' S ')' | S S" ["(()())()" "(()" "()()())"])
   (g "S = A | B\nA = 'a' A 'b' | eps\nB = 'a' B 'bb' | eps" ["aabb" "aabbbb" "aabbb" ""])
   (g "E = [Z O | O Z]\nZ = '0' E | E '0'\nO = '1' E | E '1'" ["0011" "011" "001101"])
   (g "E = '0' E '1' | '1' E '0' | E E | eps" ["0110" "010"])
   (g "S = '0' | S S | eps" ["00" ""])
   (g "S = S S | eps" ["" "0"])
   (g "S = S | eps" ["" "0"])
   (g "S = (S S)?" ["" "0"])
   (g "S = S? S" ["" "0"])
   (g "S = S S?" ["" "0"])
   (g "S = S | '0'" ["0" "1"])
   (g "E = P | '0'\nP = E+" ["0" "00" "000"])
   (g "S = A 'x' | 'y'\nA = B 'a' | S\nB = S 'b' | A" ["ybax" "yx" "yaxbax" "yb"])
   (g "S = 'a' S 'a' | 'a'" ["aaa" "aaaa"])
   (g "S = 'a' S 'a'? | 'a'" ["aaa" "aaaa"])
   (g "<S> = 'a' S 'b' | 'a'" ["aab" "ab"])
   (g "Expr = Product / Sum / Value
       Product = Expr (('*' | '/') Expr)*
       Sum = Expr (('+' | '-') Expr)*
       Value = #'[0-9]+' | '(' Expr ')'" ["1+2" "2*3" "(1)"])
   (g "S = 'if' S 'then' S 'else' S | 'if' S 'then' S | 'x'" ["ifxthenifxthenxelsex" "ifxthen"])
   (g "S = A B\nA = 'a'* 'b'*\nB = 'b'* 'a'*" ["abba" "ba" "bb" "abab"])])

(def ^:private chunks
  (for [grammar ["S = A*; A = 'a'" "<S> = A*; A = 'a'" "S = A+; A = 'a' | 'aa'" "S = 'ab'+" "<S> = 'ab'*"
                 "S = <A>*; A = 'a'" "S = C A+; C = 'c'; A = 'a'" "S = C A*; <C> = 'c'; <A> = 'a'"
                 "S = <C> A+; C = 'c'; A = 'a'" "<S> = 'c' 'b' A+; A = 'a' <'b'>?" "S = C* A+; C = 'c' | 'a'; A = 'a' 'a'?"
                 "S = (A | B)*; A = 'a'+; B = 'b'+" "S = A*; A = 'a'?" "S = C? A*; C = 'c'; A = #'[abc]'"
                 "S = <'c'> 'x'? A+; A = 'a' ','?" "S = ('a' / 'aa')+ " "S = !'b' A+; A = #'[ab]'"
                 "S = X; X = A*; A = 'a'"]]
    (only (g grammar ["aaaa" "" "caaa" "cababa" "cccaaa" "ababab" "aab" "aad" "cbab" "ca,a" "c"])
          {:optimize :memory} {} {:optimize :memory :unhide :all})))

(def ^:private abnf
  (concat
   (for [grammar ["S = A B C D E FG\nA = *'a'\nB = 2*'b'\nC = *2'c'\nD = 2'd'\nE = 2*4'e'\nFG = 2('f' 'g')"]]
     (g grammar {:input-format :abnf}
        ["aabbccddeefgfg" "bbbbbbddeeeefgfg" "bbcddeefgfg" "" "bccddeefgfg" "aaaabbbbcccddeefgfg"
         "aabbccddeefg" "aabbccddeeffgg" "AABBddeefgFG"]))
   (for [[grammar texts]
         {"S = &(A 'c') 1*'a' B\nA = 'a' [A] 'b'\n<B> = 'b' [B] 'c'" ["aaabbbccc" "aaabbbc"]
          "S = <*1space> (A / B) *(<space> (A / B)) <*1space>\nA = #'BEER'\nB = #'SCHNITZEL'\nspace = #'\\s+'"
          [" BEER SCHNITZEL BEER " "BEER X"]
          "S = %d42-91" ["*" "[" "A" ")" "\\"]
          "S = %x30.31 / %b110010 / %d51-53" ["01" "2" "4" "6"]
          "S = 'a'\nS =/ 'b' S\nS =/ T\nT = 'c'" ["a" "bbc" "bb"]
          "S = A\n<A> = 'a'\nA =/ 'b'" ["a" "b" "c"]
          "S = 1*DIGIT [\".\" *DIGIT] ; comment\n ; more\nT = S" ["12.5" "3." "x"]
          "S = 1*ALPHA SP 1*HEXDIG CRLF" ["ab 1F\r\n" "ab 1F" "ab-"]
          "S = DQUOTE *(VCHAR / WSP) DQUOTE" ["\"a b\"" "\"a"]
          "S = LWSP 'x'" [" x" "\r\n x" "\r\n\tx" "y"]
          "S = 1*BIT / 2OCTET / CTL" ["0101" "zz" "\u0001"]
          "S = !'b' 1*3CHAR &'!' '!'" ["ab!" "b!" "abc!" "abcd!"]
          "S = 'Hi' \"Lo\"" ["Hilo" "HILO" "ho"]
          "S = 3'a'" ["aaa" "aa" "aaaa" "AAA"]
          "S = 2*3('a' / 'aa')" ["aaaa" "aaaaaa" "a" "aaaaaaa"]
          "S = 0'a' 'b'" ["b" "ab"]
          "S = 0*1'a' 0*2'b'" ["" "abb" "bbb"]
          "S = 1*1'a'" ["a" "aa"]}]
     (g grammar {:input-format :abnf} texts))
   [(g "S = 'Hi'" {:input-format :abnf :string-ci false} ["Hi" "hi"])
    (g "S = 'Hi'" {:input-format :abnf :string-ci true} ["Hi" "hi"])
    (g "s = a-Rule B\nA-rule = 'x'\nb = digit" {:input-format :abnf :abnf-case-insensitive true} ["x1" "xx"])
    (g "s = a\nA = 'x'" {:input-format :abnf} [])
    (enlive (g "S = 1*A 2B\nA = 'a'\n<B> = %x62" {:input-format :abnf} ["aabb" "ab"]))]))

(def ^:private options
  (concat
   (for [ws [:standard :comma "whitespace = #'\\s+'" "ws = #'\\s+' | comment; comment = '(*' #'[a-z ]*' '*)'"
             "<ws> = (#'\\s' | ',')+"]
         [grammar texts] {"S = A B\n<A> = 'foo'\n<B> = #'\\d+'" ["foo 123" " foo123 " "foo, 123" "foo (*x*) 123" "foo x"]
                          "sentence = token+\n<token> = word | number\nword = #'[a-zA-Z]+'\nnumber = #'[0-9]+'"
                          [" abc 123   45 de " "a,b (*c*) 1" "a ?"]
                          "S = <'a'> !'b' 'c' / &'a' 'a'* eps" ["a c" " a a " "a b"]
                          "<S> = 'a'" [" a " "b"]}]
     (g grammar {:auto-whitespace ws} texts))
   [(g "S = 'Hi' #'x'" {:string-ci false} ["Hix" "hix"])
    (g "S = 'Hi' #'x'" {:string-ci true} ["Hix" "hIx" "hiX"])
    (g "A = 'a' B\nB = 'b'" {:start :B} ["b" "ab"])
    (only (g "A = 'a' B\nB = 'b' C*\n<C> = 'c'" ["b" "ab" "bcc" "ccc"])
          {:start :B} {:start :A} {:start :C} {:start :C :partial true} {:start :B :total true}
          {:start :B :unhide :all} {:start :B :optimize :memory})
    (g "S = token (<ws> token)*
        ws = #'\\s+'
        keyword/hello = 'hello'
        keyword.namespaced/bye = 'bye'
        <keyword> = keyword/hello | keyword.namespaced/bye
        identifier = #'\\S+'
        token = keyword / identifier"
       {:allow-namespaced-nts true} ["bye" "hello x bye"])]))

(def ^:private failures
  (concat
   (for [[grammar texts]
         {"Start = (#'[^x]+' | <'xx'>)+" ["\rxa" "\nxa" "\r\nxa" "a\r\nbxa" "\r\n\r\nxa" "a\rb\nc\r\nxa"]
          "Start = #'[^x]+' 'x'" ["a\r\n" "a\r\nb" "a\n\n" "ab\ncd"]
          "S = #'\\s*' 'x'" ["\t\t  y" "\r\ny\r\nz" "\ty\tz"]
          "S = \"a\\\"b\" | #\"\\\"c\" | 'x\\'y' | \"\\t\\n\\\\\" | #'\\d\\'e'" ["a\"b" "\"c" "x'y" "\t\n\\" "1'e" "z"]
          "S = 'a' !('b' | 'c' 'd') #'[a-z]+'" ["ab" "acd" "ace" "a1"]
          "S = 'a' (B | !B 'c')\nB = 'b' / 'bb'" ["ab" "ac" "abb" "ad"]
          "S = 'a'? 'b'? &'c'" ["ab" "" "abc"]
          "S = 'x' | 'y' | #'z'" ["" "w"]
          "S = L*\nL = #'[^\\n]+' <'\\n'>" ["ab\ncd\n" "ab\ncd" "\n"]
          "S = (W <NL>?)*\nW = #'[a-z]+' (' ' #'[a-z]+')?\nNL = '\\n'" ["ab c\nde\n\nf" "ab\nc d\ne"]}]
     (g grammar texts))
   (map #(only (g % [""]) {})
        ["" "S" "S = " "S = 'a" "S = 'a' |" "S = A" "S = 'a' | 'b' / 'c'" "S = 'a' / 'b' | 'c'" "S = (A" "S = A)"
         "S = 'a'\nT = )" "S = X\nX = Y\nY = Z" "S := A B | C\nC := (A | B) C" "S = 'a' (* open" "S = 'a' {'b'"
         "= 'a'" "S 'a'" "S = eps = 'a'" "<S = 'a'" "S = <>" "S = ()" "S = *" "S = &" "S = 'a' ;; T = 'b'"
         "(* A comment about this grammar\n*split* (across) lines *)\n(* And some (* nested *) comments *)\nS = (A*)\nA = 'a'"
         "S = 'a' S | Epsilon;\nC = 'b'.\nD = A" "S = A, B?, (C C)*, D+, E" "epsilon = 'a'" "S = epsilonx; epsilonx = 'a'"
         "S = #'a' (* c *) 'b' (* d *) ;" "S='a'T='b'" "S = 'a' T = 'b'" "S = A&B; A='a';B='b'"
         "S = 'a'\nS = 'b'"])
   (map #(only (g % {:input-format :abnf} [""]) {})
        ["" "S" "S = " "S = \"a" "S = A" "S = 'a' |" "S = %x" "S = %z1" "S = 2*" "S = ('a'" "S = ['a'" "1S = 'a'"
         "S = 'a'\n" "\n S = 'a' ; c" "S = 'a'T = 'b'" "S = <'a'> T\n<T> = 'b'" "S = 'a'\nS = 'b'"
         "S = 'a' 'b' / 'c' ('d' / 'e')" "S = !'a' &'b' ['c'] *'d' 1*'e' 2'f' *2'g' 2*3'h' 1*1'i'" "S = 2*3 'a'"])))

(def ^:private printing
  (map #(only (g % [""]) {})
       ["S = ('a' | 'b') 'c' ('d' / 'e')? ('f' 'g')+ (('h'))* 'i'"
        "S = 'a' | ('b' / 'c') | ('d' | 'e') | 'f' 'g'"
        "S = 'a' / ('b' | 'c') / 'd' 'e'"
        "S = &('a' | 'b') !('c' 'd') &'e'? !(!'f') 'g'"
        "S = <'a'> <'b'>* <'c' 'd'> <'e' | 'f'>+\n<T> = <S>"
        "S = <('a' | 'b') 'c'> <('a' / 'b')?>"
        "S = \"\\\"\" '\"' '\\'' \"'\" '\\\\' '\\n' '\\t' '\\u0041' #'\\d\\s+\\\\' #'\"' #\"'\" #'\\'' #\"\\\"\""
        "S = #'a\tb' #'(?x) a # c\n b'"]))

(def ^:private ordered
  "Grammars whose parses must come in a particular order. Unordered choices
   have no defined order, so there are none here."
  (for [[grammar texts]
        {"S = 'aa'+ / 'a'+" ["aaaa" "aaaaa"]
         "S = ('aa'+ / 'a'+) 'b'" ["aaaab"]
         "S = A / B / C\nA = #'[abc]'\nB = #'[ab]'\nC = 'a'" ["a" "b" "c"]
         "S = C / B / A\nA = #'[abc]'\nB = #'[ab]'\nC = 'a'" ["a" "b" "c"]
         "S = Even / Odd\nEven = 'aa'*\nOdd = 'a'+" ["aaaa" "aaa"]
         "S = K / I\nK = 'if' / 'in'\nI = #'[a-z]+'" ["if" "in" "it"]
         "S = 'a' / eps" ["" "a"]
         "S = X 'c'\nX = (Y / Z) / W\nY = 'a' 'b'\nZ = 'ab'\nW = #'a.'" ["abc"]}]
    (assoc (only (g grammar texts) {} {:total true}) :ordered true)))

(def grammars
  (vec (concat core
               (map #(only (enlive %) {} {:total true} {:unhide :all} {:optimize :memory}) core)
               operators
               (map #(only (enlive %) {} {:total true}) (take 30 operators))
               chunks
               (map enlive (take 9 chunks))
               abnf options failures printing ordered)))
