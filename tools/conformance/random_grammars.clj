(ns random-grammars
  "Random small grammars, along with texts that have a fair chance of matching."
  (:require [clojure.string :as str])
  (:import java.util.Random))

(def ^:private ^:dynamic ^Random *random*)

(defn- pick [coll] (nth coll (.nextInt *random* (count coll))))
(defn- chance [p] (< (.nextDouble *random*) p))
(defn- between [lo hi] (+ lo (.nextInt *random* (inc (- hi lo)))))

(def ^:private strings ["a" "a" "b" "b" "ab" "aa" "ba" "A"])

;; Patterns with texts they match.
(def ^:private regexes
  {"a+" ["a" "aa"], "[ab]" ["a" "b"], "b*" ["" "b" "bb"], "a|ab" ["a"]
   "ab?" ["a" "ab"], "(?i)b" ["b" "B"], "a(?=b)" ["a"], "[^a]" ["b"]})

(def ^:private characters
  {"%x61" "a", "%d98" "b", "%x61-62" "b", "%b1100001.1100010" "ab"})

(defn- leaf [format names]
  (let [n (.nextDouble *random*)]
    (cond
      (< n 0.40) [:string (pick strings)]
      (< n 0.75) [:nt (pick names)]
      (< n 0.90) [:regex (pick (sort (keys regexes)))]
      (= format :abnf) [:char (pick (sort (keys characters)))]
      :else [:epsilon])))

(defn- expression [format names depth]
  (if (or (zero? depth) (chance 0.2))
    (leaf format names)
    (let [sub #(expression format names (dec depth))
          subs #(vec (repeatedly (between 2 3) sub))
          n (.nextDouble *random*)]
      (cond
        (< n 0.30) (into [:cat] (subs))
        (< n 0.55) (into [:alt] (subs))
        (< n 0.62) (if (= format :abnf)
                     [:rep (sub) (pick ["2" "1*2" "*2" "2*3" "0*2" "2*" "1" "0" "*1" "1*"])]
                     [:ord (sub) (sub)])
        (< n 0.70) [:opt (sub)]
        (< n 0.78) [:star (sub)]
        (< n 0.85) [:plus (sub)]
        (< n 0.93) [:hide (sub)]
        (< n 0.96) [:look (sub)]
        :else [:neg (sub)]))))

(defmulti ^:private render (fn [format [tag]] [format tag]))

(defn- group
  "Renders an expression, in parentheses if it is of one of the given kinds."
  [format kinds e]
  (if (contains? kinds (first e))
    (str "(" (render format e) ")")
    (render format e)))

(def ^:private compound #{:cat :alt :ord :look :neg})

(defmethod render :default [format [tag a b]]
  (case tag
    :string (str "'" a "'")
    :nt a
    :regex (str "#'" a "'")
    :char a
    :epsilon "eps"
    :hide (str "<" (render format a) ">")
    :look (str "&" (group format (conj compound :rep :star :plus) a))
    :neg (str "!" (group format (conj compound :rep :star :plus) a))))
(defmethod render [:ebnf :cat] [f [_ & es]] (str/join " " (map #(group f #{:alt :ord :cat} %) es)))
(defmethod render [:ebnf :alt] [f [_ & es]] (str/join " | " (map #(group f #{:alt :ord} %) es)))
(defmethod render [:ebnf :ord] [f [_ a b]] (str (group f #{:alt :ord} a) " / " (group f #{:alt} b)))
(defmethod render [:ebnf :opt] [f [_ e]] (str (group f compound e) "?"))
(defmethod render [:ebnf :star] [f [_ e]] (str (group f compound e) "*"))
(defmethod render [:ebnf :plus] [f [_ e]] (str (group f compound e) "+"))
(def ^:private abnf-compound #{:cat :alt :look :neg :rep :star :plus})
(defmethod render [:abnf :cat] [f [_ & es]] (str/join " " (map #(group f #{:alt :cat} %) es)))
(defmethod render [:abnf :alt] [f [_ & es]] (str/join " / " (map #(group f #{:alt} %) es)))
(defmethod render [:abnf :opt] [f [_ e]] (str "[" (render f e) "]"))
(defmethod render [:abnf :star] [f [_ e]] (str "*" (group f abnf-compound e)))
(defmethod render [:abnf :plus] [f [_ e]] (str "1*" (group f abnf-compound e)))
(defmethod render [:abnf :rep] [f [_ e n]] (str n (group f abnf-compound e)))

(defn- sample
  "Derives a text from an expression, ignoring lookahead."
  [rules depth [tag a b :as e]]
  (let [sub #(sample rules (dec depth) %)]
    (if (neg? depth)
      ""
      (case tag
        :string a
        :nt (sub (rules a))
        :regex (pick (regexes a))
        :char (characters a)
        (:epsilon :look :neg) ""
        :hide (sub a)
        :cat (str/join (map sub (rest e)))
        (:alt :ord) (sub (pick (rest e)))
        :opt (if (chance 0.5) (sub a) "")
        :star (str/join (repeatedly (between 0 2) #(sub a)))
        (:plus :rep) (str/join (repeatedly (between 1 2) #(sub a)))))))

(defn- text [rules start max-length]
  (let [s (if (chance 0.75)
            (sample rules 7 (rules start))
            (str/join (repeatedly (between 0 5) #(pick ["a" "b"]))))
        s (if (chance 0.15) (str s (pick ["a" "b" "c"])) s)]
    (subs s 0 (min max-length (count s)))))

(defn- parse-options [names]
  (cond-> {}
    (chance 0.15) (assoc :partial true)
    (chance 0.25) (assoc :total true)
    (chance 0.20) (assoc :unhide (pick [:content :tags :all]))
    (chance 0.15) (assoc :optimize :memory)
    (chance 0.10) (assoc :start (keyword (pick names)))))

(defn- grammar [format max-length]
  (let [names (subvec ["S" "A" "B" "C"] 0 (between 1 4))
        rules (into {} (for [n names] [n (expression format names (between 1 3))]))
        spec (str/join "\n" (for [n names]
                              (str (if (chance 0.2) (str "<" n ">") n) " = " (render format (rules n)))))
        whitespace (when (and (= format :ebnf) (chance 0.1)) (pick [:standard :comma]))
        ci (when (chance 0.1) (pick [true false]))
        spaced #(if whitespace (str/replace % #"(?=.)" (fn [_] (pick ["" "" " "]))) %)
        cased #(if ci (str/join (map (fn [c] (if (chance 0.3) (str/upper-case c) (str c))) %)) %)]
    {:grammar spec
     :options (cond-> {}
                (= format :abnf) (assoc :input-format :abnf)
                (chance 0.2) (assoc :output-format :enlive)
                whitespace (assoc :auto-whitespace whitespace)
                (some? ci) (assoc :string-ci ci))
     :cases (vec (distinct (for [_ (range 4)]
                             (let [options (parse-options names)
                                   start (name (:start options :S))]
                               [(cased (spaced (text rules start max-length))) options]))))}))

(defn grammars [format n seed]
  (binding [*random* (Random. seed)]
    (doall (repeatedly n #(grammar format 7)))))
