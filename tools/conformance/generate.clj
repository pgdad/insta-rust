(ns generate
  "Runs grammars through the original instaparse and records what it does.
   Usage: clojure -M -m generate ../../crates/instaparse/tests/data/conformance.jsonl

   To test more random grammars, pass their number and a random seed as well,
   write to another file, and set CONFORMANCE_FILE to its path when running
   `cargo test --test conformance`."
  (:require [clojure.data.json :as json]
            [clojure.java.io :as io]
            [clojure.string :as str]
            [curated]
            [random-grammars]
            [instaparse.abnf :as abnf]
            [instaparse.core :as insta]
            [instaparse.failure :as failure]
            [instaparse.gll :as gll]
            [instaparse.line-col :as line-col]
            [instaparse.repeat :as repeat]
            [instaparse.viz :as viz]))

;; Some parses never end. Counting steps, rather than time, makes it
;; reproducible where they are cut off.
(def ^:dynamic *steps-left* nil)
(def max-steps 30000)
(def max-parses 40)

(alter-var-root #'gll/step
                (fn [step]
                  (fn [stack]
                    (when (and *steps-left* (neg? (vswap! *steps-left* dec)))
                      (throw (ex-info "too many steps" {::too-many-steps true})))
                    (step stack))))

;; Instaparse finds parses in rounds, and stops after a round without a new one
;; even if there is work left. This makes it carry on.
(def ^:dynamic *exhaustive* false)

(alter-var-root #'gll/run
                (fn [run]
                  (fn exhaustive-run
                    ([tramp] (run tramp))
                    ([tramp found?]
                     (or (run tramp found?)
                         (when (and *exhaustive* found? (seq @(:next-stack tramp)))
                           (recur tramp true)))))))

;; When optimizing for memory, instaparse can't tell where results without
;; position information end. It guesses, and is often wrong.
(def ^:dynamic *guessed* nil)

(alter-var-root #'viz/span
                (fn [span]
                  (fn [tree]
                    (let [result (span tree)]
                      (when (and *guessed* (nil? result) (not (string? tree)))
                        (vreset! *guessed* true))
                      result))))

;; It also gives up if there is nothing to show for the chunks it found.
(alter-var-root #'repeat/empty-result?
                (fn [empty-result?]
                  (fn [result]
                    (let [empty (empty-result? result)]
                      (when (and *guessed* empty) (vreset! *guessed* true))
                      empty))))

(defn- in-simple-chunks?
  "Compound chunks may have position information, but it's wrong."
  [grammar start]
  (let [{:keys [tag parser parsers]} (grammar start)
        simple? #(contains? #{:nt :string :string-ci :char :regexp} (:tag %))]
    (if (= tag :cat)
      (and (= (count parsers) 2) (simple? (first parsers))
           (or (nil? (:parser (last parsers))) (simple? (:parser (last parsers)))))
      (or (nil? parser) (simple? parser)))))

;; Results that only differ in positions count as the same, and it's arbitrary
;; which one is kept. This makes the positions part of the results.
(def ^:dynamic *show-positions* false)

(alter-var-root #'gll/safe-with-meta
                (fn [safe-with-meta]
                  (fn [node {::gll/keys [start-index end-index] :as positions}]
                    (let [span [start-index end-index]]
                      (safe-with-meta
                       (cond (not *show-positions*) node
                             (map? node) (assoc node :tag (keyword (str (:tag node) span)))
                             (vector? node) (into [(keyword (str (first node) span))] (rest node))
                             :else node)
                       positions)))))

(defn- out-of-steps? [e] (::too-many-steps (ex-data e)))

(defn- tree->str [tree] (if (nil? tree) "()" (pr-str tree)))

(defn- element? [node]
  (or (and (map? node) (contains? node :tag))
      (and (vector? node) (keyword? (first node)))))

(defn- children [node]
  (cond (map? node) (:content node)
        (vector? node) (rest node)
        :else node))

(defn- elements [tree]
  (filter element? (tree-seq #(or (element? %) (sequential? %)) children tree)))

(defn- positions
  "Metadata of the tree as a whole, and of each element, in document order."
  [tree ks]
  (vec (mapcat (fn [node] (map #(get (meta node) % -1) ks)) (cons tree (elements tree)))))

(defn- take-parses
  "Up to `max-parses` trees, and whether there may be more."
  [parses]
  (loop [parses parses, found []]
    (let [more (try (seq parses)
                    (catch clojure.lang.ExceptionInfo e
                      (if (out-of-steps? e) ::stop (throw e))))]
      (cond (= more ::stop) [found true]
            (nil? more) [found false]
            (= (count found) max-parses) [found true]
            :else (recur (rest more) (conj found (first more)))))))

(defn- describe-failure [{:keys [index line column text reason]}]
  {:index index :line line :column column :text text
   :expected (->> reason
                  (map #(str (with-out-str (failure/print-reason (:expecting %)))
                             (when (:full %) " (followed by end-of-string)")))
                  distinct sort vec)})

(defn- option-value [v]
  (if (keyword? v) (subs (str v) 1) v))

(defn- options->json [options]
  (into (sorted-map) (for [[k v] options] [(name k) (option-value v)])))

(defn- all-parses
  "The complete set of parses, if it's small enough."
  [parser text args]
  (binding [*exhaustive* true
            *steps-left* (volatile! max-steps)]
    (let [[trees more?] (take-parses (apply insta/parses parser text args))]
      (when-not more? trees))))

(defn- optimize
  "The tree that instaparse finds with its memory-saving strategy, or false if
   it falls back to the normal one."
  [parser text args start]
  (binding [*guessed* (volatile! (not (in-simple-chunks? (:grammar parser) start)))
            *steps-left* (volatile! max-steps)]
    (let [tree (try (apply insta/parse parser text args)
                    ;; The guess was beyond the end of the text.
                    (catch IndexOutOfBoundsException e
                      (when-not @*guessed* (throw e))))]
      (cond @*guessed* "guessed"
            (repeat/used-memory-optimization? tree) (tree->str tree)
            :else false))))

(defn- run-case [parser [text options]]
  (binding [*steps-left* (volatile! max-steps)]
    (let [args (mapcat identity options)
          base (cond-> {:text text}
                 (seq options) (assoc :options (options->json options)))
          with-positions
          (fn [record tree]
            (cond-> (assoc record :spans (positions tree [::gll/start-index ::gll/end-index]))
              (str/includes? text "\n")
              (assoc :line-cols (positions (line-col/add-line-col-spans text tree)
                                           [::gll/start-line ::gll/start-column
                                            ::gll/end-line ::gll/end-column]))))]
      (try
        (let [args-to-parses (mapcat identity (dissoc options :optimize))
              all (apply insta/parses parser text args-to-parses)
              [trees more?] (take-parses all)
              complete (when-not (or more? (empty? trees))
                         (all-parses parser text args-to-parses))
              failure (insta/get-failure all)]
          (cond
            ;; Without any result there is nothing to compare.
            (and (empty? trees) more?) nil
            (empty? trees) (assoc base :failure (describe-failure failure))
            :else (cond-> (assoc base :trees (mapv tree->str (if more? (take 4 trees) trees)))
                    ;; There are at least this many.
                    more? (assoc :more (count trees))
                    ;; The original stopped too early.
                    (and (not more?) (not= (count complete) (count trees)))
                    (assoc :complete (some->> complete (mapv tree->str)))
                    failure (assoc :failure (describe-failure failure))
                    (and complete
                         (= (count complete)
                            (count (binding [*show-positions* true]
                                     (all-parses parser text args-to-parses)))))
                    (with-positions (first trees))
                    (and (:optimize options) (not (:total options)))
                    (assoc :optimized (optimize parser text args
                                         (:start options (:start-production parser)))))))
        (catch clojure.lang.ExceptionInfo e
          (when-not (out-of-steps? e) (throw e)))
        (catch StackOverflowError _ nil)))))

(defn- nullable? [grammar visited {:keys [tag parser parsers parser1 parser2 keyword regexp min]}]
  (let [sub #(nullable? grammar visited %)]
    (case tag
      (:epsilon :opt :star :look :neg) true
      (:string :string-ci :char) false
      :regexp (some? (re-matches regexp ""))
      :plus (sub parser)
      :rep (or (zero? min) (sub parser))
      :alt (boolean (some sub parsers))
      :ord (or (sub parser1) (sub parser2))
      :cat (every? sub parsers)
      :nt (and (not (visited keyword))
               (nullable? grammar (conj visited keyword) (grammar keyword))))))

(defn- expressions [grammar]
  (mapcat #(tree-seq map? (fn [{:keys [parser parsers parser1 parser2]}]
                            (remove nil? (concat [parser parser1 parser2] parsers)))
                     %)
          (vals grammar)))

(defn- traits
  "Properties of a grammar that matter for known differences."
  [grammar]
  (let [all (expressions grammar)]
    (cond-> []
      (some #(and (= (:tag %) :rep) (nullable? grammar #{} (:parser %))) all) (conj "empty-rep")
      (some #(and (= (:tag %) :rep) (> (:min %) 1)) all) (conj "min-rep")
      (some #(and (= (:tag %) :rep) (zero? (:max %))) all) (conj "zero-rep")
      (some #(= (:tag %) :neg) all) (conj "neg"))))

(defn- build [grammar options]
  (let [ws (:auto-whitespace options)
        options (cond-> options
                  (string? ws) (assoc :auto-whitespace (insta/parser ws)))]
    (binding [abnf/*case-insensitive* (:abnf-case-insensitive options false)]
      (apply insta/parser grammar :no-slurp true
             (mapcat identity (dissoc options :abnf-case-insensitive))))))

(defn- error-kind [message]
  (cond (str/includes? message "Error parsing grammar") "syntax"
        (str/includes? message "occurs on the right-hand side") "undefined"
        :else message))

(defn- run-grammar [{:keys [grammar options cases ordered]}]
  (let [base (cond-> {:grammar grammar}
               (seq options) (assoc :options (options->json options))
               ordered (assoc :ordered true))
        parser (try (build grammar options)
                    (catch Throwable e e))]
    (if (instance? Throwable parser)
      (let [message (str (ex-message parser))
            [_ line column] (re-find #"at line (\d+), column (\d+)" message)]
        (cond-> (assoc base :error (error-kind message))
          line (assoc :position [(parse-long line) (parse-long column)])))
      (assoc base
             :printed (str/trimr (pr-str parser))
             :traits (traits (:grammar parser))
             :cases (vec (keep #(run-case parser %) cases))))))

(defn -main [path & [n seed]]
  (let [n (if n (parse-long n) 3600)
        seed (if seed (parse-long seed) 1)
        grammars (concat curated/grammars
                         (random-grammars/grammars :ebnf (* 2 (quot n 3)) seed)
                         (random-grammars/grammars :abnf (quot n 3) (inc seed)))
        results (binding [*print-namespace-maps* false] (doall (pmap run-grammar grammars)))]
    (with-open [out (io/writer path)]
      (doseq [result results]
        (.write out (json/write-str result :escape-unicode false :escape-slash false))
        (.write out "\n")))
    (println (count results) "grammars," (reduce + (map #(count (:cases %)) results)) "cases")
    (shutdown-agents)))
